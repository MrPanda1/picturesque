//! The command API shared by every transport.
//!
//! The UI calls commands by name with JSON arguments. The Tauri shell and
//! the development HTTP server both forward those calls to [`Api::call`],
//! so behaviour is defined once (ADR-0010).

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use ts_rs::TS;

use crate::analysis::technical::{QualityView, TechnicalAnalyzer};
use crate::analysis::{AnalysisService, Analyzer, PrioritizeArgs};
use crate::hooks::EventHooks;
use crate::info;
use crate::library::{FacetsArgs, PhotoArgs, PhotoDetail, PhotoQuery};
use crate::pipeline::{
    ImportPipeline, JobsArgs, LogArgs, PipelineDeps, PipelineError, RetryArgs, ScanArgs,
    SourceWatchArgs,
};
use crate::ports::catalog::{AnalyzerId, PhotoCatalog};
use crate::ports::events::EventSink;
use crate::ports::fs::FileSystem;
use crate::ports::images::ImageDecoder;
use crate::ports::metadata::MetadataReader;
use crate::ports::pipeline::LogLevel;
use crate::ports::pipeline::PipelineStore;
use crate::ports::pixels::PixelLoader;
use crate::ports::settings::SettingsStore;
use crate::routing::{
    PrintArgs, PrintHistoryArgs, PrintedArgs, RejectArgs, ReprintArgs, ResolveArgs, RoutingError,
    RoutingService, SetPaperArgs,
};
use crate::series::{ChooseBestArgs, EditSeriesArgs, SeriesService};
use crate::settings::{SettingsError, SettingsService, SettingsUpdate};
use crate::thumbnails::{ImageSize, ThumbnailError, ThumbnailService};
use picturesque_core::photo::{PairView, PhotoId};
use picturesque_core::ranking::Candidate;

/// Category of an API failure. Transports map it to their own error form
/// (for example an HTTP status code).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ApiErrorCode {
    UnknownCommand,
    InvalidArguments,
    /// The thing asked for (for example a photo) does not exist.
    NotFound,
    /// Print, Reject or Undo did not happen; the message tells the
    /// operator why and where the photo is.
    RoutingFailed,
    /// A print stopped after some of its copies reached the Print folder,
    /// or before the original reached Completed. The original is still in
    /// Review; `open_operations` lists the print and `resolve_operation`
    /// finishes or cancels it.
    PrintIncomplete,
    Internal,
}

/// Error returned by a command, serialized as `{ "code": ..., "message": ... }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ApiError {
    pub code: ApiErrorCode,
    pub message: String,
}

impl ApiError {
    pub fn new(code: ApiErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ApiErrorCode::Internal, message)
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ApiError {}

/// Infrastructure the use cases run on, built by the entry point (desktop
/// shell or development server).
#[derive(Clone)]
pub struct AppContext {
    pub settings_store: Arc<dyn SettingsStore>,
    pub catalog: Arc<dyn PhotoCatalog>,
    pub fs: Arc<dyn FileSystem>,
    pub metadata: Arc<dyn MetadataReader>,
    pub events: Arc<dyn EventSink>,
    pub decoder: Arc<dyn ImageDecoder>,
    /// Folder for cached thumbnails and previews.
    pub cache_dir: PathBuf,
    pub pixels: Arc<dyn PixelLoader>,
    /// Analyses run in the background over every photo.
    pub analyzers: Vec<Arc<dyn Analyzer>>,
    /// Import sources, jobs and the pipeline log (usually the catalog).
    pub pipeline_store: Arc<dyn PipelineStore>,
    /// Change notifications for watched import folders.
    pub watcher: Arc<dyn crate::ports::watcher::FolderWatcher>,
    /// The operation journal, in the home catalog so it outlives a folder
    /// session (ADR-0020).
    pub journal: Arc<dyn crate::ports::journal::OperationJournal>,
    /// How long arriving files must stay unchanged before they are shown
    /// ([`crate::pipeline::SETTLE`]; none in tests).
    pub settle: std::time::Duration,
}

impl fmt::Debug for AppContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppContext").finish_non_exhaustive()
    }
}

/// What analysis says about one photo (`get_photo`).
struct Analyzed {
    quality: Option<QualityView>,
    score: Option<f32>,
}

/// Entry point for UI commands.
///
/// `call` is synchronous; transports run it on a blocking thread so use
/// cases can do file and database I/O directly.
pub struct Api {
    settings: SettingsService,
    thumbnails: Arc<ThumbnailService>,
    catalog: Arc<dyn PhotoCatalog>,
    analysis: Arc<AnalysisService>,
    series: Arc<SeriesService>,
    pipeline: Arc<ImportPipeline>,
    routing: RoutingService,
    /// What startup recovery did, until the UI asks (`recovery_report`).
    recovered: std::sync::Mutex<Vec<String>>,
}

impl fmt::Debug for Api {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Api").finish_non_exhaustive()
    }
}

impl Api {
    /// Builds the use cases; nothing runs until
    /// [`start_background_work`](Self::start_background_work).
    pub fn new(ctx: AppContext) -> Result<Self, ApiError> {
        let thumbnails = Arc::new(ThumbnailService::new(
            Arc::clone(&ctx.catalog),
            Arc::clone(&ctx.settings_store),
            Arc::clone(&ctx.fs),
            ctx.decoder,
            ctx.cache_dir,
        ));
        let events = Arc::new(EventHooks::new(ctx.events));
        let analyzers = ctx.analyzers;
        let analysis = Arc::new(AnalysisService::new(
            Arc::clone(&ctx.catalog),
            Arc::clone(&thumbnails),
            ctx.pixels,
            analyzers,
            Arc::clone(&events) as Arc<dyn EventSink>,
        ));
        let _ = events.analysis.set(Arc::clone(&analysis));
        let series = Arc::new(SeriesService::new(
            Arc::clone(&ctx.catalog),
            Arc::clone(&ctx.settings_store),
            Arc::clone(&events) as Arc<dyn EventSink>,
        ));
        let _ = events.series.set(Arc::clone(&series));
        let pipeline = Arc::new(ImportPipeline::new(PipelineDeps {
            store: Arc::clone(&ctx.pipeline_store),
            catalog: Arc::clone(&ctx.catalog),
            settings: Arc::clone(&ctx.settings_store),
            fs: Arc::clone(&ctx.fs),
            metadata: Arc::clone(&ctx.metadata),
            events: Arc::clone(&events) as Arc<dyn EventSink>,
            watcher: Arc::clone(&ctx.watcher),
            journal: Arc::clone(&ctx.journal),
            settle: ctx.settle,
        }));
        {
            // Each imported photo gets its thumbnail, analysis and series.
            let (thumbnails, analysis, series) = (
                Arc::clone(&thumbnails),
                Arc::clone(&analysis),
                Arc::clone(&series),
            );
            pipeline.on_imported(move || {
                thumbnails.prefill_in_background();
                analysis.wake();
                series.notify();
            });
        }
        let routing = RoutingService::new(
            Arc::clone(&ctx.catalog),
            Arc::clone(&ctx.pipeline_store),
            Arc::clone(&ctx.fs),
            Arc::clone(&ctx.settings_store),
            ctx.journal,
        );
        Ok(Self {
            pipeline,
            routing,
            recovered: std::sync::Mutex::default(),
            settings: SettingsService::new(ctx.settings_store, Arc::clone(&ctx.fs)),
            thumbnails,
            catalog: ctx.catalog,
            analysis,
            series,
        })
    }

    /// Catalogues a photo moved back into the open folder now, rather than
    /// when the watcher notices: its jobs were forgotten when it left, so
    /// the scan finds it as new. Returns its id once catalogued.
    fn catalogue_again(&self, restored: &Path, others: &[&Path]) -> Option<i64> {
        let root = self.pipeline.open_folder()?;
        let relative = restored.strip_prefix(&root).ok()?;
        // Undo put its files back complete: no need to wait for them. All
        // trusted before the one scan, which clears the trust.
        for path in others.iter().copied().chain([restored]) {
            self.pipeline.trust_complete(path);
        }
        self.pipeline
            .scan_now(&std::collections::HashSet::from([None]));
        // ponytail: imports everything queued, the restored photo last; fine
        // while photos arrive one by one. Import just that job if arrivals
        // ever back up.
        self.pipeline.run_until_idle();
        self.catalog
            .all_photos()
            .ok()?
            .into_iter()
            .find(|p| p.assets.primary().path == relative)
            .map(|p| p.id.0)
    }

    /// A photo's current analysis results, read for display.
    fn analyzed(&self, id: PhotoId) -> Result<Analyzed, ApiError> {
        let results = self.catalog.analysis(id).map_err(catalog_error)?;
        let current = |analyzer: AnalyzerId| {
            results
                .iter()
                .find(|(name, version, _)| *name == analyzer.name && *version == analyzer.version)
                .map(|(_, _, result)| result)
        };
        let quality = current(TechnicalAnalyzer::ID).and_then(QualityView::from_result);
        let score = picturesque_core::ranking::photo_quality(&Candidate {
            id,
            scores: current(TechnicalAnalyzer::ID)
                .and_then(|r| serde_json::from_value(r.clone()).ok()),
        });
        Ok(Analyzed { quality, score })
    }

    /// Reconciles operations a crash interrupted with the files (ADR-0020).
    /// Run once at startup, before the first scan of Review; the UI reads
    /// what it did with `recovery_report`.
    pub fn recover(&self) {
        let lines = self.routing.recover();
        self.recovered
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .extend(lines);
    }

    /// Starts background work that should run while the app is open:
    /// generating missing thumbnails and analyzing
    /// photos. Called by entry points, not tests.
    pub fn start_background_work(&self) {
        self.thumbnails.prefill_in_background();
        self.analysis.start(analysis_workers());
        self.series.start();
        self.pipeline.start();
    }

    /// Stops all background work, before the
    /// `Api` is replaced by another session's (ADR-0013). Work in progress
    /// finishes its current step; the catalog stays consistent.
    pub fn shutdown(&self) {
        self.pipeline.stop();
        self.analysis.stop();
        self.series.stop();
        self.thumbnails.stop();
    }

    /// Registers the open folder, scans it and imports what it finds, on
    /// the calling thread (tests and tools). Returns the number of photos
    /// processed.
    pub fn run_imports(&self) -> usize {
        let _ = self.pipeline.register_open_folder();
        self.pipeline.resume();
        self.pipeline
            .scan_settled(&std::collections::HashSet::from([None]));
        let imported = self.pipeline.run_until_idle();
        self.thumbnails.wait_for_prefill();
        imported
    }

    /// Waits for background thumbnail generation (tests and tools).
    pub fn wait_for_thumbnails(&self) {
        self.thumbnails.wait_for_prefill();
    }

    /// Recomputes series now (tests and tools).
    pub fn recompute_series(&self) -> Result<usize, ApiError> {
        self.series.recompute().map_err(catalog_error)
    }

    /// Runs all pending analysis on the calling thread (tests and tools).
    pub fn run_analysis(&self) -> usize {
        self.analysis.run_until_idle()
    }

    /// Resolves an image request path `{size}/{photo_id}[/{view}]` (as used
    /// by the `picturesque://` protocol and `/api/images/`) to the cached
    /// file. `view` is `image` or `raw`, the file of a RAW+JPEG pair to show;
    /// without it, the `pair_view` setting decides. `printed/{size}/{operation}`
    /// is the JPEG a print copied, in Completed (the Printed tab). A query
    /// (`?v=`) is ignored.
    pub fn image_request(&self, path: &str) -> Result<PathBuf, ApiError> {
        let invalid = || {
            ApiError::new(
                ApiErrorCode::InvalidArguments,
                format!("invalid image path `{path}`"),
            )
        };
        let path = path.split('?').next().unwrap_or_default();
        if let Some(rest) = path.trim_matches('/').strip_prefix("printed/") {
            let (size, op) = rest.split_once('/').ok_or_else(invalid)?;
            let size = ImageSize::from_name(size).ok_or_else(invalid)?;
            let op: i64 = op.parse().map_err(|_| invalid())?;
            return self.printed_image(op, size);
        }
        let mut parts = path.trim_matches('/').split('/');
        let (Some(size), Some(id), view, None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(invalid());
        };
        let size = ImageSize::from_name(size).ok_or_else(invalid)?;
        let id: i64 = id.parse().map_err(|_| invalid())?;
        let view = view
            .map(|v| PairView::from_name(v).ok_or_else(invalid))
            .transpose()?;
        self.image_path(id, size, view)
    }

    /// Path of a photo's cached image, generating it if needed. Images are
    /// served as files by each transport rather than through JSON. `view`
    /// defaults to the `pair_view` setting.
    pub fn image_path(
        &self,
        photo_id: i64,
        size: ImageSize,
        view: Option<PairView>,
    ) -> Result<PathBuf, ApiError> {
        let view = match view {
            Some(view) => Ok(view),
            None => self.thumbnails.pair_view(),
        };
        view.and_then(|view| {
            let upright = self.thumbnails.upright()?;
            self.thumbnails
                .image(PhotoId(photo_id), size, view, upright)
        })
        .map_err(thumbnail_error)
    }

    /// The cached image of the JPEG print `op` copied.
    fn printed_image(&self, op: i64, size: ImageSize) -> Result<PathBuf, ApiError> {
        let (file, hash) = self
            .routing
            .printed_file(op)
            .map_err(routing_error)?
            .ok_or_else(|| {
                ApiError::new(ApiErrorCode::NotFound, format!("There is no print {op}."))
            })?;
        self.thumbnails
            .upright()
            .and_then(|upright| self.thumbnails.image_of_file(&file, &hash, size, upright))
            .map_err(thumbnail_error)
    }

    fn require_photo(&self, photo_id: i64) -> Result<(), ApiError> {
        match self
            .catalog
            .photo(PhotoId(photo_id))
            .map_err(catalog_error)?
        {
            Some(_) => Ok(()),
            None => Err(ApiError::new(
                ApiErrorCode::NotFound,
                format!("There is no photo {photo_id}."),
            )),
        }
    }

    /// Runs `command` with JSON `args` and returns its JSON result.
    pub fn call(&self, command: &str, args: Value) -> Result<Value, ApiError> {
        match command {
            "app_info" => {
                no_args(command, &args)?;
                respond(info::app_info())
            }
            "get_settings" => {
                no_args(command, &args)?;
                respond(self.settings.get().map_err(settings_error)?)
            }
            "update_settings" => {
                let update: SettingsUpdate = parse_args(command, args)?;
                let series_changed = update.series.is_some() || update.ranking.is_some();
                let settings = self.settings.update(update).map_err(settings_error)?;
                if series_changed {
                    self.series.recompute().map_err(catalog_error)?;
                }
                respond(settings)
            }
            "query_photos" => {
                let query: PhotoQuery = parse_args(
                    command,
                    if args.is_null() {
                        Value::Object(Default::default())
                    } else {
                        args
                    },
                )?;
                query
                    .validate()
                    .map_err(|m| ApiError::new(ApiErrorCode::InvalidArguments, m))?;
                respond(self.catalog.query(&query).map_err(catalog_error)?)
            }
            "get_photo" => {
                let PhotoArgs { photo_id } = parse_args(command, args)?;
                let id = PhotoId(photo_id);
                let photo = self
                    .catalog
                    .photo(id)
                    .map_err(catalog_error)?
                    .ok_or_else(|| {
                        ApiError::new(
                            ApiErrorCode::NotFound,
                            format!("There is no photo {photo_id}."),
                        )
                    })?;
                let mut detail = PhotoDetail::new(&photo);
                let analyzed = self.analyzed(id)?;
                detail.quality = analyzed.quality;
                detail.score = analyzed.score;
                respond(detail)
            }
            "photo_facets" => {
                let FacetsArgs { filter } = if args.is_null() {
                    FacetsArgs::default()
                } else {
                    parse_args(command, args)?
                };
                if let Some(f) = &filter {
                    f.validate()
                        .map_err(|m| ApiError::new(ApiErrorCode::InvalidArguments, m))?;
                }
                respond(
                    self.catalog
                        .facets(filter.as_ref())
                        .map_err(catalog_error)?,
                )
            }
            "library_stats" => {
                no_args(command, &args)?;
                respond(crate::stats::summarize(
                    self.catalog.gear_usage().map_err(catalog_error)?,
                ))
            }
            "list_import_sources" => {
                no_args(command, &args)?;
                respond(self.pipeline.sources().map_err(pipeline_error)?)
            }
            "set_import_source_watch" => {
                let SourceWatchArgs { id, watch } = parse_args(command, args)?;
                respond(self.pipeline.set_watch(id, watch).map_err(pipeline_error)?)
            }
            "scan_import_sources" => {
                let ScanArgs { id } = if args.is_null() {
                    ScanArgs::default()
                } else {
                    parse_args(command, args)?
                };
                self.pipeline.request_scan(id);
                respond(self.pipeline.status())
            }
            "pipeline_status" => {
                no_args(command, &args)?;
                respond(self.pipeline.status())
            }
            "pipeline_jobs" => {
                let JobsArgs {
                    filter,
                    limit,
                    before,
                } = if args.is_null() {
                    JobsArgs::default()
                } else {
                    parse_args(command, args)?
                };
                let view = self.thumbnails.pair_view().unwrap_or_default();
                let upright = self.thumbnails.upright().unwrap_or(true);
                let details = |id: PhotoId| {
                    let thumbnail = self
                        .catalog
                        .photo(id)
                        .ok()
                        .flatten()
                        .is_some_and(|p| self.thumbnails.has_grid(&p, view, upright));
                    (thumbnail, self.analysis.progress_of(id))
                };
                respond(
                    self.pipeline
                        .jobs(
                            filter.unwrap_or_default(),
                            limit.unwrap_or(100),
                            before,
                            &details,
                        )
                        .map_err(pipeline_error)?,
                )
            }
            "pipeline_log" => {
                let LogArgs {
                    min_level,
                    limit,
                    before,
                } = if args.is_null() {
                    LogArgs::default()
                } else {
                    parse_args(command, args)?
                };
                respond(
                    self.pipeline
                        .log_entries(
                            min_level.unwrap_or(LogLevel::Info),
                            limit.unwrap_or(200),
                            before,
                        )
                        .map_err(pipeline_error)?,
                )
            }
            "retry_failed_imports" => {
                let RetryArgs { ids } = if args.is_null() {
                    RetryArgs::default()
                } else {
                    parse_args(command, args)?
                };
                self.pipeline
                    .retry(ids.as_deref())
                    .map_err(pipeline_error)?;
                respond(self.pipeline.status())
            }
            "analysis_status" => {
                no_args(command, &args)?;
                respond(self.analysis.status())
            }
            "prioritize_analysis" => {
                let PrioritizeArgs { photo_ids } = parse_args(command, args)?;
                let ids: Vec<PhotoId> = photo_ids.into_iter().map(PhotoId).collect();
                self.analysis.prioritize(&ids);
                respond(self.analysis.status())
            }
            "photo_series" => {
                let PhotoArgs { photo_id } = parse_args(command, args)?;
                self.require_photo(photo_id)?;
                respond(self.series.view(PhotoId(photo_id)).map_err(catalog_error)?)
            }
            "edit_series" => {
                let EditSeriesArgs { photo_id, edit } = parse_args(command, args)?;
                self.require_photo(photo_id)?;
                respond(
                    self.series
                        .edit(PhotoId(photo_id), edit.map(Into::into))
                        .map_err(catalog_error)?,
                )
            }
            "choose_best" => {
                let ChooseBestArgs { photo_id, best } = parse_args(command, args)?;
                self.require_photo(photo_id)?;
                respond(
                    self.series
                        .choose_best(PhotoId(photo_id), best)
                        .map_err(catalog_error)?,
                )
            }
            "reject_photo" => {
                let RejectArgs { photo_id } = parse_args(command, args)?;
                let result = self
                    .routing
                    .reject(PhotoId(photo_id))
                    .map_err(routing_error)?;
                // Series and scores follow the catalog; the UI reloads
                // its photos when the command returns.
                self.series.notify();
                respond(result)
            }
            "print_photo" => {
                let PrintArgs {
                    photo_id,
                    copies,
                    reject_rest,
                } = parse_args(command, args)?;
                let result = self.routing.print(PhotoId(photo_id), copies, reject_rest);
                // A print stopped halfway may still have moved nothing, but
                // the catalog follows the files either way.
                self.series.notify();
                respond(result.map_err(routing_error)?)
            }
            "reprint_photo" => {
                let ReprintArgs { operation, copies } = parse_args(command, args)?;
                respond(
                    self.routing
                        .reprint(operation, copies)
                        .map_err(routing_error)?,
                )
            }
            "printed_photos" => {
                let PrintedArgs { since } = parse_args(command, args)?;
                respond(self.routing.printed(&since).map_err(routing_error)?)
            }
            "paper_status" => {
                no_args(command, &args)?;
                respond(self.routing.paper_status().map_err(routing_error)?)
            }
            "set_paper_left" => {
                let SetPaperArgs { left } = parse_args(command, args)?;
                respond(self.routing.set_paper_left(left).map_err(routing_error)?)
            }
            "print_history" => {
                let PrintHistoryArgs {
                    since,
                    utc_offset_minutes,
                } = parse_args(command, args)?;
                respond(
                    self.routing
                        .print_history(&since, utc_offset_minutes)
                        .map_err(routing_error)?,
                )
            }
            "open_operations" => {
                no_args(command, &args)?;
                respond(self.routing.open_operations().map_err(routing_error)?)
            }
            "resolve_operation" => {
                let ResolveArgs { operation, action } = parse_args(command, args)?;
                let result = self.routing.resolve(operation, action);
                self.series.notify();
                // Files put back or moved on are taken as they are now.
                self.pipeline.request_scan(None);
                respond(result.map_err(routing_error)?)
            }
            "recovery_report" => {
                no_args(command, &args)?;
                // Told once: the list empties as it is read.
                let lines = std::mem::take(
                    &mut *self
                        .recovered
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()),
                );
                respond(lines)
            }
            "undo_last" => {
                no_args(command, &args)?;
                let mut result = match self.routing.undo() {
                    Ok(r) => r,
                    Err(e) => {
                        // Part of a batch may be back: catalogued soon.
                        self.pipeline.request_scan(None);
                        return Err(routing_error(e));
                    }
                };
                // A reprint's photo stays in Completed: nothing to catalogue.
                if let Some(undone) = result.as_mut().filter(|u| !u.reprint) {
                    let others: Vec<&Path> = undone.batch_restored.iter().map(Path::new).collect();
                    undone.photo_id = self.catalogue_again(Path::new(&undone.restored), &others);
                }
                respond(result)
            }
            _ => Err(ApiError::new(
                ApiErrorCode::UnknownCommand,
                format!("unknown command `{command}`"),
            )),
        }
    }
}

fn thumbnail_error(e: ThumbnailError) -> ApiError {
    match e {
        ThumbnailError::NotFound(_) | ThumbnailError::FileGone(_) => {
            ApiError::new(ApiErrorCode::NotFound, e.to_string())
        }
        ThumbnailError::NoFolder => ApiError::new(ApiErrorCode::InvalidArguments, e.to_string()),
        ThumbnailError::Decode(_) | ThumbnailError::Storage(_) => ApiError::internal(e.to_string()),
    }
}

fn routing_error(e: RoutingError) -> ApiError {
    match e {
        RoutingError::Failed(m) => ApiError::new(ApiErrorCode::RoutingFailed, m),
        RoutingError::Incomplete(m) => ApiError::new(ApiErrorCode::PrintIncomplete, m),
        RoutingError::Invalid(m) => ApiError::new(ApiErrorCode::InvalidArguments, m),
        RoutingError::NotFound(m) => ApiError::new(ApiErrorCode::NotFound, m),
        RoutingError::Storage(e) => catalog_error(e),
    }
}

/// Half the cores (at least one), leaving the rest for the UI and imports.
fn analysis_workers() -> usize {
    std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).max(1))
}

fn pipeline_error(e: PipelineError) -> ApiError {
    match e {
        PipelineError::Invalid(_) => ApiError::new(ApiErrorCode::InvalidArguments, e.to_string()),
        PipelineError::Catalog(e) => catalog_error(e),
    }
}

fn catalog_error(e: crate::ports::catalog::CatalogError) -> ApiError {
    ApiError::internal(e.to_string())
}

fn settings_error(e: SettingsError) -> ApiError {
    match e {
        SettingsError::Invalid(msg) => ApiError::new(ApiErrorCode::InvalidArguments, msg),
        SettingsError::Storage(e) => ApiError::internal(e.to_string()),
    }
}

/// Accepts a missing argument (`null`) or an empty object.
fn no_args(command: &str, args: &Value) -> Result<(), ApiError> {
    match args {
        Value::Null => Ok(()),
        Value::Object(map) if map.is_empty() => Ok(()),
        _ => Err(ApiError::new(
            ApiErrorCode::InvalidArguments,
            format!("`{command}` takes no arguments"),
        )),
    }
}

fn parse_args<T: DeserializeOwned>(command: &str, args: Value) -> Result<T, ApiError> {
    serde_json::from_value(args).map_err(|e| {
        ApiError::new(
            ApiErrorCode::InvalidArguments,
            format!("invalid arguments for `{command}`: {e}"),
        )
    })
}

fn respond<T: Serialize>(result: T) -> Result<Value, ApiError> {
    serde_json::to_value(result).map_err(|e| ApiError::internal(format!("serialize result: {e}")))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::testing::{FakeMetadata, MemFs, TestWorld};

    fn api() -> Api {
        Api::new(TestWorld::new(MemFs::new(), FakeMetadata::default()).context()).unwrap()
    }

    #[test]
    fn app_info_returns_name_and_version() {
        let result = api()
            .call("app_info", Value::Null)
            .expect("app_info succeeds");

        assert_eq!(
            result,
            json!({ "name": "LionsLens", "version": env!("CARGO_PKG_VERSION") })
        );
    }

    #[test]
    fn app_info_accepts_empty_object_arguments() {
        assert!(api().call("app_info", json!({})).is_ok());
    }

    #[test]
    fn app_info_rejects_arguments() {
        let err = api()
            .call("app_info", json!({ "unexpected": 1 }))
            .expect_err("arguments are rejected");

        assert_eq!(err.code, ApiErrorCode::InvalidArguments);
    }

    #[test]
    fn unknown_command_is_reported() {
        let err = api()
            .call("does_not_exist", Value::Null)
            .expect_err("unknown command fails");

        assert_eq!(err.code, ApiErrorCode::UnknownCommand);
        assert!(err.message.contains("does_not_exist"));
    }

    #[test]
    fn errors_serialize_with_snake_case_codes() {
        let err = ApiError::new(ApiErrorCode::InvalidArguments, "bad");

        assert_eq!(
            serde_json::to_value(err).expect("serializes"),
            json!({ "code": "invalid_arguments", "message": "bad" })
        );
    }

    #[test]
    fn get_settings_returns_defaults() {
        let result = api().call("get_settings", Value::Null).unwrap();

        assert_eq!(
            result,
            json!({
                "series": { "max_gap_seconds": 10, "max_distance": 16 },
                "ranking": { "sharpness": 0.6, "exposure": 0.3, "noise": 0.1 },
                "import": { "rescan_minutes": 5 },
                "onboarding": { "tour_done": false },
                "open_folder": null,
                "recent_folders": [],
                "pair_view": "image",
                "print_folder": null,
                "reject_folder": null,
                "completed_folder": null,
                "staging_folder": null,
                "copies": { "default": 1, "max": 99 },
                "auto_advance": true,
                "confirm_reject": false,
                "confirm_copies": true,
                "reject_rest": true,
                "paper": { "per_pack": 150, "left": 150, "used_then": 0 },
                "apply_orientation": true,
                "reopen_last_folder": true,
                "start_maximized": true
            })
        );
    }

    #[test]
    fn update_settings_applies_and_returns_settings() {
        let api = api();

        let result = api
            .call("update_settings", json!({ "pair_view": "raw" }))
            .unwrap();

        assert_eq!(result["pair_view"], "raw");
        assert_eq!(api.call("get_settings", Value::Null).unwrap(), result);
    }

    #[test]
    fn invalid_settings_are_invalid_arguments() {
        let err = api()
            .call(
                "update_settings",
                json!({ "import": { "rescan_minutes": 5000 } }),
            )
            .unwrap_err();

        assert_eq!(err.code, ApiErrorCode::InvalidArguments);
        assert!(err.message.contains("once a day"));
    }

    #[test]
    fn unknown_settings_fields_are_rejected() {
        let err = api()
            .call("update_settings", json!({ "colour": "blue" }))
            .unwrap_err();

        assert_eq!(err.code, ApiErrorCode::InvalidArguments);
    }

    #[test]
    fn removed_culling_commands_are_unknown() {
        for command in [
            "set_decisions",
            "plan_reject_move",
            "move_rejects",
            "undo_reject_move",
            "reanalyze_photos",
        ] {
            let err = api().call(command, json!({})).unwrap_err();
            assert_eq!(err.code, ApiErrorCode::UnknownCommand, "{command}");
        }
    }
}
