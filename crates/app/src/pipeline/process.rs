//! Cataloguing one job: read, duplicate check, catalogue in place.

use std::path::Path;

use picturesque_core::grouping::base_name;
use picturesque_core::hash::ContentHash;
use picturesque_core::media::{AssetRole, MediaFormat};
use picturesque_core::photo::{Asset, NewPhoto, PhotoAssets, PhotoId};

use super::read::{self, PlannedFile, Readers, read_one};
use super::{CATALOG_FULL, ImportPipeline, file_name, job_path, modified_ns};
use crate::ports::catalog::CatalogError;
use crate::ports::fs::{FileSystem, jpeg_complete};
use crate::ports::pipeline::{Job, JobFile, JobStage, LogLevel};
use crate::scan::SourcePhoto;

impl ImportPipeline {
    /// Catalogues one photo where it is. Returns why importing must pause
    /// (the catalog disk is full) instead of failing the photo.
    pub(super) fn process(&self, root: &Path, job: &Job) -> Option<&'static str> {
        let name = file_name(job_path(&job.files));
        let fail = |message: String| {
            self.set_stage(job, JobStage::Failed, None, Some(&message));
            self.log(
                LogLevel::Error,
                Some(job.id),
                None,
                &format!("{name}: {message}"),
            );
            None
        };

        if job.files.is_empty() {
            return fail("its files were not found; it is imported again if they reappear".into());
        }

        // 1. Read.
        self.set_stage(job, JobStage::Reading, None, None);
        let fs = self.deps.fs.as_ref();
        let changed = || {
            job.files.iter().find(|f| {
                fs.stamp(&f.path).map(|s| s.size).ok() != Some(f.size)
                    || modified_ns(fs, &f.path) != f.modified_ns
            })
        };
        // The next scan queues it again with its files as they are then.
        let changed_message = |f: &JobFile| {
            format!(
                "{} changed since it was found; it will be imported again",
                file_name(&f.path)
            )
        };
        if let Some(changed) = changed() {
            return fail(changed_message(changed));
        }
        // A JPEG cut short (a copy that stalled, then stopped) is damaged,
        // not still arriving: the scan waited for it to settle.
        let cut = job.files.iter().find(|f| {
            f.format == MediaFormat::Jpeg && jpeg_complete(fs, &f.path, f.size) == Ok(false)
        });
        if let Some(cut) = cut {
            return fail(changed().map_or_else(
                || {
                    format!(
                        "the JPEG is incomplete; copy {} into the folder again",
                        file_name(&cut.path)
                    )
                },
                changed_message,
            ));
        }
        let source = SourcePhoto {
            raw: job
                .files
                .iter()
                .find(|f| f.format == MediaFormat::Raw)
                .map(to_source),
            image: job
                .files
                .iter()
                .find(|f| f.format != MediaFormat::Raw && f.format.role() != AssetRole::Sidecar)
                .map(to_source),
            sidecars: sidecars_next_to(fs, &job.files),
        };
        if source.raw.is_none() && source.image.is_none() {
            return fail("no RAW or image file".into());
        }
        let readers = Readers {
            fs: self.deps.fs.as_ref(),
            metadata: self.deps.metadata.as_ref(),
        };
        let mut photo = read_one(&readers, &source);
        if let Some(reason) = &photo.reason {
            // Still being written: not corrupt, it is read again once done.
            return fail(changed().map_or_else(|| reason.clone(), changed_message));
        }

        // 2. Duplicate check: hash media files whose size is already
        //    catalogued.
        let sizes = {
            let mut cached = self.media_sizes.lock().expect("sizes lock");
            if cached.is_none() {
                *cached = self.deps.catalog.media_sizes().ok();
            }
            cached.clone().unwrap_or_default()
        };
        for file in photo
            .files
            .iter_mut()
            .filter(|f| f.format.role() != AssetRole::Sidecar && sizes.contains(&f.size))
        {
            match self.deps.fs.hash_file(&file.source) {
                Ok((hash, _)) => {
                    file.hash = Some(hash);
                    match self.deps.catalog.photo_with_media_hash(&hash) {
                        Ok(Some(existing)) => {
                            let message =
                                format!("{} is already catalogued", file_name(&file.source));
                            self.set_stage(
                                job,
                                JobStage::Duplicate,
                                Some(existing),
                                Some(&message),
                            );
                            self.log(
                                LogLevel::Warn,
                                Some(job.id),
                                Some(existing),
                                &format!("{name}: skipped, {message}"),
                            );
                            return None;
                        }
                        Ok(None) => {}
                        Err(e) => return fail(e.to_string()),
                    }
                }
                Err(e) => return fail(format!("cannot read {}: {e}", file_name(&file.source))),
            }
        }

        // 3. Take the files as they are.
        let mut found = Vec::new();
        for file in &photo.files {
            let Ok(target) = file.source.strip_prefix(root) else {
                return fail(format!("{} is outside the folder", file_name(&file.source)));
            };
            let hash = match file.hash {
                Some(hash) => hash,
                None => match self.deps.fs.hash_file(&file.source) {
                    Ok((hash, _)) => hash,
                    Err(e) => {
                        return fail(format!("cannot read {}: {e}", file_name(&file.source)));
                    }
                },
            };
            let mut file = file.clone();
            file.target = target.to_path_buf();
            found.push((file, hash));
        }
        self.catalogue(job, &name, &photo, found)
    }
    /// Adds the photo with the files found in place.
    pub(super) fn catalogue(
        &self,
        job: &Job,
        name: &str,
        photo: &read::ReadPhoto,
        files: Vec<(PlannedFile, ContentHash)>,
    ) -> Option<&'static str> {
        let fail = |message: String| {
            self.set_stage(job, JobStage::Failed, None, Some(&message));
            self.log(
                LogLevel::Error,
                Some(job.id),
                None,
                &format!("{name}: {message}"),
            );
            None
        };
        let assets = files
            .iter()
            .map(|(file, hash)| Asset {
                format: file.format,
                path: file.target.clone(),
                size: file.size,
                hash: *hash,
            })
            .collect();
        let new = match PhotoAssets::new(assets) {
            Ok(assets) => NewPhoto {
                metadata: photo.metadata.clone(),
                assets,
            },
            Err(e) => return fail(e.to_string()),
        };
        let photo_id = match self.insert_replacing(&new) {
            Ok(id) => id,
            Err(CatalogError::Full) => return Some(CATALOG_FULL),
            Err(e) => return fail(e.to_string()),
        };
        if let Some(sizes) = self.media_sizes.lock().expect("sizes lock").as_mut() {
            sizes.extend(files.iter().map(|(f, _)| f.size));
        }
        self.set_stage(job, JobStage::Imported, Some(photo_id), None);
        self.log(
            LogLevel::Info,
            Some(job.id),
            Some(photo_id),
            &format!("{name}: catalogued in place"),
        );
        if let Some(hook) = self.on_imported.lock().expect("hook lock").as_ref() {
            hook();
        }
        None
    }
}

impl ImportPipeline {
    /// Inserts `new`. A photo already catalogued with these contents (by
    /// an attempt that stopped before recording it) is returned. A photo
    /// at one of these paths whose file was since rewritten is stale: it
    /// is replaced, so the catalog follows the file.
    fn insert_replacing(&self, new: &NewPhoto) -> Result<PhotoId, CatalogError> {
        let catalog = self.deps.catalog.as_ref();
        match catalog.insert_photo(new) {
            Err(CatalogError::Duplicate(what)) => {
                if let Some(id) = catalog.photo_with_media_hash(&new.assets.primary().hash)? {
                    return Ok(id);
                }
                let stale = catalog.all_photos()?.into_iter().find(|p| {
                    p.assets
                        .iter()
                        .any(|a| new.assets.iter().any(|n| n.path == a.path))
                });
                let Some(stale) = stale else {
                    return Err(CatalogError::Duplicate(what));
                };
                catalog.remove_photo(stale.id)?;
                catalog.insert_photo(new)
            }
            other => other,
        }
    }
}

/// Sidecars next to a photo's files, named the darktable way
/// (`IMG_1.CR3.xmp`) or the Lightroom way (`IMG_1.xmp`).
fn sidecars_next_to(fs: &dyn FileSystem, files: &[JobFile]) -> Vec<crate::scan::SourceFile> {
    let mut found: Vec<crate::scan::SourceFile> = Vec::new();
    for file in files {
        let (Some(dir), Some(name)) = (file.path.parent(), file.path.file_name()) else {
            continue;
        };
        let name = name.to_string_lossy();
        let base = base_name(&name).unwrap_or(&name).to_owned();
        for candidate in [
            format!("{name}.xmp"),
            format!("{name}.XMP"),
            format!("{base}.xmp"),
            format!("{base}.XMP"),
        ] {
            let path = dir.join(candidate);
            // `.xmp` and `.XMP` are one file on Windows.
            let same = |f: &crate::scan::SourceFile| {
                f.path
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&path.to_string_lossy())
            };
            if found.iter().any(same) {
                continue;
            }
            if let Ok(stamp) = fs.stamp(&path) {
                found.push(crate::scan::SourceFile {
                    path,
                    format: MediaFormat::Xmp,
                    size: stamp.size,
                    modified: stamp.modified,
                });
            }
        }
    }
    found
}

fn to_source(f: &JobFile) -> crate::scan::SourceFile {
    crate::scan::SourceFile {
        path: f.path.clone(),
        format: f.format,
        size: f.size,
        modified: None,
    }
}
