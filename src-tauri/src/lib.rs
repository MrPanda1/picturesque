//! Picturesque desktop shell: wires the application layer into Tauri.
//!
//! The UI calls every command through the single `api` Tauri command,
//! which forwards to `picturesque_app::api::Api`, and receives backend
//! events as the `app-event` Tauri event (ADR-0010).

use std::sync::Arc;

use picturesque_app::ports::events::{AppEvent, EventSink};
use picturesque_app::ports::settings::SettingsStore;
use picturesque_app::sessions::Host;
use picturesque_app::work::WorkTracker;
use picturesque_infra::catalog::SqliteCatalog;
use picturesque_infra::sessions::StandardSessions;
use tauri::{AppHandle, Emitter, Manager, RunEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

mod commands;
mod images;
mod tray;

use tray::Tray;

/// Name of the Tauri event carrying [`AppEvent`]s.
pub const EVENT_NAME: &str = "app-event";

struct TauriEvents(AppHandle);

impl EventSink for TauriEvents {
    fn emit(&self, event: &AppEvent) {
        let _ = self.0.emit(EVENT_NAME, event);
        if let Some(tray) = self.0.try_state::<Arc<Tray>>() {
            tray.observe(event);
        }
    }
}

/// Builds and runs the Tauri application.
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .register_asynchronous_uri_scheme_protocol("picturesque", |ctx, request, responder| {
            // No host when another instance is running and this one exits.
            let Some(host) = ctx.app_handle().try_state::<Arc<Host>>() else {
                let mut unavailable = tauri::http::Response::new(Vec::new());
                *unavailable.status_mut() = tauri::http::StatusCode::SERVICE_UNAVAILABLE;
                responder.respond(unavailable);
                return;
            };
            let api = host.inner().api();
            let path = request.uri().path().to_owned();
            let etag = request
                .headers()
                .get(tauri::http::header::IF_NONE_MATCH)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned);
            // Rendering may take a while on first request; keep the web view responsive.
            tauri::async_runtime::spawn_blocking(move || {
                responder.respond(images::image_response(&api, &path, etag.as_deref()));
            });
        })
        .on_window_event(tray::on_window_event)
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            match picturesque_infra::instance::lock_instance(&data_dir) {
                Ok(lock) => {
                    app.manage(lock);
                }
                Err(message) => {
                    // Setup runs on the main thread, so the dialog cannot
                    // block here; the app exits once it is dismissed.
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.hide();
                    }
                    app.dialog()
                        .message(message)
                        .title("Picturesque")
                        .kind(MessageDialogKind::Error)
                        .show(|_| std::process::exit(1));
                    return Ok(());
                }
            }
            // Without a tray the window cannot be brought back, so closing it
            // quits. A missing appindicator library panics when it loads.
            let handle = app.handle().clone();
            let tray = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                Tray::create(&handle, Arc::new(WorkTracker::default()))
            }));
            match tray {
                Ok(Ok(tray)) => {
                    app.manage(Arc::new(tray));
                }
                Ok(Err(e)) => eprintln!("no tray icon: {e}"),
                Err(_) => eprintln!("no tray icon: appindicator library not found"),
            }
            let catalog = Arc::new(SqliteCatalog::open(&data_dir.join("catalog.sqlite"))?);
            // The window starts hidden, so it is maximised (`start_maximized`)
            // before it is first drawn.
            if let Some(window) = app.get_webview_window("main") {
                let maximized = catalog.load_settings().map_or(true, |s| s.start_maximized);
                if maximized {
                    let _ = window.maximize();
                }
                let _ = window.show();
            }
            let sessions = StandardSessions::new(
                data_dir,
                app.path().app_cache_dir()?,
                catalog.clone(),
                Arc::new(TauriEvents(app.handle().clone())),
            );
            let host = Host::start(Arc::new(sessions), catalog)?;
            app.manage(Arc::new(host));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![commands::api])
        .build(tauri::generate_context!())
        .expect("failed to start Picturesque")
        .run(|app, event| {
            // Background work stops cleanly before the catalog closes.
            if let RunEvent::Exit = event
                && let Some(host) = app.try_state::<Arc<Host>>()
            {
                host.shutdown();
            }
        });
}
