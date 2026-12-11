use std::sync::Mutex;

use super::*;
use crate::testing::MemFs;

mod folders;

/// Settings kept in memory.
#[derive(Default)]
pub struct MemorySettings(pub Mutex<Option<Settings>>);

impl SettingsStore for MemorySettings {
    fn load_settings(&self) -> Result<Settings, CatalogError> {
        Ok(self.0.lock().unwrap().clone().unwrap_or_default())
    }

    fn save_settings(&self, settings: &Settings) -> Result<(), CatalogError> {
        *self.0.lock().unwrap() = Some(settings.clone());
        Ok(())
    }
}

fn service() -> (SettingsService, Arc<MemorySettings>) {
    service_on(MemFs::new())
}

fn service_on(fs: MemFs) -> (SettingsService, Arc<MemorySettings>) {
    let store = Arc::new(MemorySettings::default());
    (SettingsService::new(store.clone(), Arc::new(fs)), store)
}

#[test]
fn defaults_when_nothing_is_saved() {
    let (service, _) = service();

    assert_eq!(service.get().unwrap(), Settings::default());
}

#[test]
fn invalid_update_saves_nothing() {
    let (service, store) = service();

    let result = service.update(SettingsUpdate {
        pair_view: Some(PairView::Raw),
        series: Some(SeriesSettings {
            max_gap_seconds: 0,
            max_distance: 0,
        }),
        ..Default::default()
    });

    assert!(result.is_err());
    assert_eq!(store.load_settings().unwrap(), Settings::default());
}

#[test]
fn stored_settings_missing_fields_take_defaults() {
    let settings: Settings = serde_json::from_str("{}").unwrap();

    assert_eq!(settings, Settings::default());
}

#[test]
fn stored_settings_with_removed_fields_still_load() {
    let settings: Settings = serde_json::from_str(
        r#"{"library_root": "/photos/Clean", "path_template": "{year}",
            "delete_after_import": true, "open_folder": "/shoot",
            "auto_pick": {"enabled": true, "min_quality": 0.5},
            "pair_view": "raw"}"#,
    )
    .unwrap();

    assert_eq!(settings.open_folder, Some("/shoot".into()));
    assert_eq!(settings.pair_view, PairView::Raw);
}

#[test]
fn saves_valid_series_thresholds_and_rejects_others() {
    let (service, store) = service();
    let series = SeriesSettings {
        max_gap_seconds: 90,
        max_distance: 12,
    };

    let saved = service
        .update(SettingsUpdate {
            series: Some(series),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(saved.series, series);
    assert_eq!(
        store
            .load_settings()
            .unwrap()
            .series
            .thresholds()
            .max_gap_seconds,
        90
    );

    for bad in [
        SeriesSettings {
            max_gap_seconds: 0,
            max_distance: 10,
        },
        SeriesSettings {
            max_gap_seconds: 3601,
            max_distance: 10,
        },
        SeriesSettings {
            max_gap_seconds: 30,
            max_distance: 33,
        },
    ] {
        let err = service
            .update(SettingsUpdate {
                series: Some(bad),
                ..Default::default()
            })
            .unwrap_err();
        assert!(matches!(err, SettingsError::Invalid(_)), "{bad:?}");
    }
    assert_eq!(store.load_settings().unwrap().series, series);
}

#[test]
fn partial_series_settings_take_defaults() {
    let settings: Settings = serde_json::from_str(r#"{"series": {"max_gap_seconds": 5}}"#).unwrap();
    assert_eq!(settings.series.max_gap_seconds, 5);
    assert_eq!(
        settings.series.max_distance,
        SeriesSettings::default().max_distance
    );
}

#[test]
fn rescan_interval_is_validated() {
    let (service, _) = service();
    assert_eq!(service.get().unwrap().import.rescan_minutes, 5);
    for (minutes, ok) in [(0, true), (1440, true), (1441, false)] {
        let result = service.update(SettingsUpdate {
            import: Some(ImportSettings {
                rescan_minutes: minutes,
            }),
            ..Default::default()
        });
        assert_eq!(result.is_ok(), ok, "{minutes}");
    }
    assert_eq!(service.get().unwrap().import.rescan_minutes, 1440);
}

#[test]
fn remembers_that_the_culling_tour_was_seen() {
    let (service, _) = service();
    assert!(!service.get().unwrap().onboarding.tour_done);

    let saved = service
        .update(SettingsUpdate {
            onboarding: Some(OnboardingSettings { tour_done: true }),
            ..Default::default()
        })
        .unwrap();
    assert!(saved.onboarding.tour_done);
    assert!(service.get().unwrap().onboarding.tour_done);
}
