use std::path::{Path, PathBuf};

use super::*;

/// Folders for the station, with the Review folder open.
fn station() -> (SettingsService, Arc<MemorySettings>) {
    let fs = MemFs::new()
        .dir("/review/sub")
        .dir("/print/inner")
        .dir("/reject")
        .dir("/completed")
        .dir("/staging")
        .dir("/other/staging")
        .volume("/other")
        .dir("/REVIEW")
        .dir("/ro")
        .read_only("/ro")
        .file("/afile", b"x");
    let (service, store) = service_on(fs);
    store
        .save_settings(&Settings {
            open_folder: Some("/review".into()),
            ..Default::default()
        })
        .unwrap();
    (service, store)
}

fn folders(print: Option<&str>, reject: Option<&str>, completed: Option<&str>) -> SettingsUpdate {
    let some = |p: Option<&str>| p.map(|p| Some(PathBuf::from(p)));
    SettingsUpdate {
        print_folder: some(print),
        reject_folder: some(reject),
        completed_folder: some(completed),
        ..Default::default()
    }
}

#[test]
fn refuses_invalid_folders_and_saves_nothing() {
    for (update, says) in [
        (folders(Some("print"), None, None), "full path"),
        (folders(Some("/missing"), None, None), "does not exist"),
        (folders(Some("/afile"), None, None), "not a folder"),
        (folders(Some("/ro"), None, None), "not writable"),
        (folders(Some("/review"), None, None), "Review and Print"),
        (
            folders(None, Some("/review/sub"), None),
            "Reject folder `/review/sub` is inside the Review",
        ),
        (
            folders(None, None, Some("/")),
            "Review folder `/review` is inside the Completed",
        ),
        (
            folders(Some("/print"), Some("/print"), None),
            "Print and Reject",
        ),
        (
            folders(Some("/print"), None, Some("/print/inner")),
            "Completed folder `/print/inner` is inside the Print",
        ),
        (
            folders(Some("/print/inner"), Some("/print"), None),
            "Print folder `/print/inner` is inside the Reject",
        ),
    ] {
        let (service, store) = station();
        let before = store.load_settings().unwrap();

        let err = service.update(update).unwrap_err();

        let SettingsError::Invalid(msg) = err else {
            panic!("{err:?}")
        };
        assert!(msg.contains(says), "{msg} should say {says}");
        assert_eq!(store.load_settings().unwrap(), before);
    }
}

fn staging(print: Option<&str>, staging: &str) -> SettingsUpdate {
    SettingsUpdate {
        print_folder: print.map(|p| Some(PathBuf::from(p))),
        staging_folder: Some(Some(PathBuf::from(staging))),
        ..Default::default()
    }
}

#[test]
fn staging_must_be_apart_from_the_folders_and_on_the_print_volume() {
    for (update, says) in [
        (staging(None, "/missing"), "does not exist"),
        (staging(None, "/ro"), "Staging folder `/ro` cannot be used"),
        (
            staging(None, "/review/sub"),
            "Staging folder `/review/sub` is inside the Review",
        ),
        (
            staging(Some("/print"), "/print/inner"),
            "is inside the Print",
        ),
        (staging(Some("/print"), "/print"), "Print and Staging"),
        (
            staging(Some("/print"), "/other/staging"),
            "same drive as the Print",
        ),
    ] {
        let (service, store) = station();
        let before = store.load_settings().unwrap();

        let err = service.update(update).unwrap_err();

        let SettingsError::Invalid(msg) = err else {
            panic!("{err:?}")
        };
        assert!(msg.contains(says), "{msg} should say {says}");
        assert_eq!(store.load_settings().unwrap(), before);
    }
}

#[test]
fn saves_a_staging_folder_on_the_print_volume() {
    let (service, _) = station();

    let saved = service.update(staging(Some("/print"), "/staging")).unwrap();
    assert_eq!(saved.staging_folder, Some("/staging".into()));

    // Moving Print to another drive is refused while Staging is here.
    let err = service
        .update(folders(Some("/other"), None, None))
        .unwrap_err();
    assert!(err.to_string().contains("same drive"), "{err}");
    // Without Print, any drive will do until Print is chosen.
    let saved = service
        .update(SettingsUpdate {
            print_folder: Some(None),
            staging_folder: Some(Some("/other/staging".into())),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(saved.staging_folder, Some("/other/staging".into()));
}

#[test]
fn folder_names_are_compared_without_case_on_windows() {
    let (service, _) = station();

    let result = service.update(folders(Some("/REVIEW"), None, None));

    assert_eq!(result.is_err(), cfg!(windows), "{result:?}");
}

#[test]
fn saves_valid_folders_and_clears_them() {
    let (service, _) = station();

    let saved = service
        .update(folders(Some("/print"), Some("/reject"), Some("/completed")))
        .unwrap();
    assert_eq!(saved.print_folder, Some("/print".into()));
    assert_eq!(saved.reject_folder, Some("/reject".into()));
    assert_eq!(saved.completed_folder, Some("/completed".into()));

    // `null` clears a folder; absent folders stay as they are.
    let update: SettingsUpdate = serde_json::from_str(r#"{"reject_folder": null}"#).unwrap();
    assert_eq!(update.reject_folder, Some(None));
    assert_eq!(update.print_folder, None);
    let saved = service.update(update).unwrap();
    assert_eq!(saved.reject_folder, None);
    assert_eq!(saved.print_folder, Some("/print".into()));
    assert_eq!(service.get().unwrap(), saved);
}

#[cfg(windows)]
#[test]
fn print_may_be_on_another_drive() {
    let fs = MemFs::new()
        .dir(r"C:\Review")
        .dir(r"D:\Print")
        .dir(r"C:\Reject")
        .dir(r"C:\Completed");
    let (service, store) = service_on(fs);
    store
        .save_settings(&Settings {
            open_folder: Some(r"C:\Review".into()),
            ..Default::default()
        })
        .unwrap();

    let saved = service
        .update(folders(
            Some(r"D:\Print"),
            Some(r"C:\Reject"),
            Some(r"C:\Completed"),
        ))
        .unwrap();

    assert_eq!(saved.print_folder, Some(r"D:\Print".into()));
}

#[test]
fn folders_can_be_set_with_no_review_folder_open() {
    let (service, store) = station();
    store.save_settings(&Settings::default()).unwrap();

    assert!(service.update(folders(Some("/print"), None, None)).is_ok());
}

#[test]
fn review_folder_must_stay_apart_from_the_output_folders() {
    let settings = Settings {
        print_folder: Some("/print".into()),
        reject_folder: Some("/out/reject".into()),
        ..Default::default()
    };

    for (review, ok) in [
        ("/review", true),
        ("/print", false),
        ("/print/today", false),
        ("/out", false),
        ("/printing", true),
    ] {
        let result = check_review(Path::new(review), &settings);
        assert_eq!(result.is_ok(), ok, "{review}: {result:?}");
    }
}

#[test]
fn copy_counts_are_validated() {
    for (default, max, ok) in [
        (1, 99, true),
        (5, 5, true),
        (1, 1, true),
        (0, 99, false),
        (6, 5, false),
        (1, 0, false),
        (1, 100, false),
    ] {
        let (service, _) = service();
        let result = service.update(SettingsUpdate {
            copies: Some(CopySettings { default, max }),
            ..Default::default()
        });
        assert_eq!(result.is_ok(), ok, "{default}/{max}: {result:?}");
    }
}

#[test]
fn saves_printing_switches() {
    let (service, _) = service();
    let defaults = service.get().unwrap();
    assert!(defaults.auto_advance);
    assert!(!defaults.confirm_reject);
    assert!(defaults.confirm_copies);
    assert!(defaults.apply_orientation);
    assert!(defaults.reopen_last_folder);
    assert!(defaults.start_maximized);
    assert_eq!(
        defaults.copies,
        CopySettings {
            default: 1,
            max: 99
        }
    );

    let saved = service
        .update(SettingsUpdate {
            auto_advance: Some(false),
            confirm_reject: Some(true),
            confirm_copies: Some(false),
            apply_orientation: Some(false),
            reopen_last_folder: Some(false),
            start_maximized: Some(false),
            ..Default::default()
        })
        .unwrap();

    assert!(!saved.auto_advance);
    assert!(saved.confirm_reject);
    assert!(!saved.confirm_copies);
    assert!(!saved.apply_orientation);
    assert!(!saved.reopen_last_folder);
    assert!(!saved.start_maximized);
    assert_eq!(service.get().unwrap(), saved);
}

#[test]
fn settings_saved_before_the_station_folders_still_load() {
    let settings: Settings = serde_json::from_str(
        r#"{"series": {"max_gap_seconds": 10, "max_distance": 16},
            "open_folder": "/review", "recent_folders": [], "pair_view": "image"}"#,
    )
    .unwrap();

    assert_eq!(
        settings,
        Settings {
            open_folder: Some("/review".into()),
            ..Default::default()
        }
    );
    assert_eq!(settings.print_folder, None);
    assert!(settings.auto_advance);
    assert!(settings.confirm_copies);
    assert_eq!(settings.copies.max, 99);
}
