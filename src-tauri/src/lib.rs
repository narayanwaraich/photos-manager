#[cfg(test)]
pub mod bench;
pub mod commands;
pub mod database;
pub mod domain;
pub mod filesystem;
pub mod image_pipeline;
pub mod jobs;
pub mod library;
pub mod metadata;
pub mod platform;
pub mod scanner;
pub mod smoke;
pub mod watcher;

use std::path::Path;
use tauri::{Emitter, Manager};

/// Startup error covering all failure modes during application initialization (spec §12.1, D7).
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum StartupError {
    #[error("Application data directory is not usable: {0}")]
    AppDataDirNotUsable(String),

    #[error("Failed to open or migrate the photo catalogue: {0}")]
    CatalogueOpenFailed(String),

    #[error("Catalogue platform mismatch: database encoding '{found}' does not match current platform '{expected}'")]
    PlatformMismatch { expected: String, found: String },

    #[error("Failed to initialize libvips image processing library: {0}")]
    LibvipsInitFailed(String),

    #[error("Main application window could not be found or shown")]
    MainWindowNotFound,
}

impl StartupError {
    /// Stable error code string across boundary layers.
    pub fn code(&self) -> &'static str {
        match self {
            Self::AppDataDirNotUsable(_) => "app_data_dir_not_usable",
            Self::CatalogueOpenFailed(_) => "catalogue_open_failed",
            Self::PlatformMismatch { .. } => "catalogue_platform_mismatch",
            Self::LibvipsInitFailed(_) => "libvips_init_failed",
            Self::MainWindowNotFound => "main_window_not_found",
        }
    }

    /// User-facing short plain-language error message (spec D7).
    /// Centralised in one place, fixed text, never leaks raw paths, SQL, or OS errors.
    pub fn user_message(&self) -> &'static str {
        match self {
            Self::AppDataDirNotUsable(_) => {
                "The application data folder cannot be accessed or created. Please verify disk permissions."
            }
            Self::CatalogueOpenFailed(_) => {
                "The photo catalogue database could not be opened or migrated."
            }
            Self::PlatformMismatch { .. } => {
                "The photo catalogue was created on a different operating system and cannot be opened directly."
            }
            Self::LibvipsInitFailed(_) => {
                "The image processing engine (libvips) failed to initialize."
            }
            Self::MainWindowNotFound => {
                "The main application window could not be initialized."
            }
        }
    }
}

/// Headless startup function that initializes libvips, validates the app-data
/// directory, opens the SQLite catalogue, and runs database migrations (spec §2.3, §5.1, §12.1).
///
/// Can be invoked in unit/integration tests without a Tauri window or WebView runtime.
pub async fn startup_with_path(app_data_dir: &Path) -> Result<sqlx::SqlitePool, StartupError> {
    // 1. Initialise libvips once before any worker thread or UI
    image_pipeline::vips::init().map_err(|e| StartupError::LibvipsInitFailed(e.to_string()))?;

    // 2. Validate and create app-data folder
    if app_data_dir.is_file() {
        return Err(StartupError::AppDataDirNotUsable(format!(
            "App data path exists as a regular file: {}",
            app_data_dir.display()
        )));
    }
    if let Err(e) = std::fs::create_dir_all(app_data_dir) {
        return Err(StartupError::AppDataDirNotUsable(e.to_string()));
    }

    // 3. Connect to database and run migrations
    let db_path = app_data_dir.join("catalogue.db");
    let pool = database::init_pool(&db_path)
        .await
        .map_err(|err| match err {
            domain::CatalogueError::PlatformMismatch { expected, found } => {
                StartupError::PlatformMismatch { expected, found }
            }
            other => StartupError::CatalogueOpenFailed(other.to_string()),
        })?;

    Ok(pool)
}

/// Displays a native modal error dialog from Rust without requiring WebView permissions.
pub fn show_startup_error_dialog(err: &StartupError) {
    let description = format!("{}\n\nError code: {}", err.user_message(), err.code());
    let _ = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Photos Manager — Startup Error")
        .set_description(description)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

/// Shows and focuses the main window once startup and state management succeed (risk 55).
fn show_main_window(app: &tauri::AppHandle) -> Result<(), StartupError> {
    let window = app
        .get_webview_window("main")
        .ok_or(StartupError::MainWindowNotFound)?;
    window
        .show()
        .map_err(|_| StartupError::MainWindowNotFound)?;
    // Focusing is best-effort once the window is visible; ignore OS focus restrictions.
    let _ = window.set_focus();
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::get_app_info,
            commands::list_roots,
            commands::add_root,
            commands::relocate_root,
            commands::preview_remove_root,
            commands::remove_root,
            commands::start_scan,
            commands::cancel_scan,
            commands::get_auto_scan,
            commands::set_auto_scan,
            commands::count_assets,
            commands::list_assets,
            commands::list_folders,
            commands::get_asset,
            commands::set_wanted_thumbnails,
            commands::get_thumbnail_stats,
            commands::get_cache_info,
            commands::set_cache_cap,
            commands::get_background_work,
            commands::set_background_work,
            commands::get_background_status,
            commands::start_background_work,
            commands::get_asset_details,
            commands::list_filter_options,
        ])
        // Register asynchronous custom URI scheme protocol for on-demand derivatives (spec §7.2, TASK-2A l)
        // macOS: asset-thumb://localhost/<asset_id>/<kind>[?v=<version>]
        // Windows: http://asset-thumb.localhost/<asset_id>/<kind>[?v=<version>]
        .register_asynchronous_uri_scheme_protocol("asset-thumb", |ctx, request, responder| {
            let method = request.method().clone();
            let uri = request.uri().clone();

            // Validate URI syntax and method synchronously before touching state, DB, or disk.
            if let Err(status) =
                image_pipeline::derivatives::parse_asset_thumb_request(&method, &uri)
            {
                let mut resp = http::Response::new(Vec::new());
                *resp.status_mut() = status;
                responder.respond(resp);
                return;
            }

            let service = ctx
                .app_handle()
                .try_state::<std::sync::Arc<image_pipeline::derivatives::DerivativeService>>()
                .map(|state| std::sync::Arc::clone(state.inner()));

            tauri::async_runtime::spawn(async move {
                let resp = image_pipeline::derivatives::handle_protocol_request(
                    service.as_deref(),
                    &method,
                    &uri,
                )
                .await;
                responder.respond(resp);
            });
        })
        .setup(|app| {
            let app_data_dir = match app.path().app_data_dir() {
                Ok(dir) => dir,
                Err(e) => {
                    let err = StartupError::AppDataDirNotUsable(format!(
                        "Failed to resolve app data directory: {e}"
                    ));
                    eprintln!("startup failed [{}]: {}", err.code(), err);
                    show_startup_error_dialog(&err);
                    std::process::exit(1);
                }
            };

            let app_cache_dir = match app.path().app_cache_dir() {
                Ok(dir) => dir,
                Err(e) => {
                    let err = StartupError::AppDataDirNotUsable(format!(
                        "Failed to resolve app cache directory: {e}"
                    ));
                    eprintln!("startup failed [{}]: {}", err.code(), err);
                    show_startup_error_dialog(&err);
                    std::process::exit(1);
                }
            };
            if let Err(e) = std::fs::create_dir_all(&app_cache_dir) {
                let err = StartupError::AppDataDirNotUsable(format!(
                    "Failed to create app cache directory: {e}"
                ));
                eprintln!("startup failed [{}]: {}", err.code(), err);
                show_startup_error_dialog(&err);
                std::process::exit(1);
            }

            let startup_res =
                tauri::async_runtime::block_on(async { startup_with_path(&app_data_dir).await });

            match startup_res {
                Ok(pool) => {
                    // Startup reconciliation: transition running, cancelling, queued jobs to failed/interrupted (Decision f)
                    tauri::async_runtime::block_on(async {
                        let error_msg = commands::fixed_message_for_code("interrupted");
                        let now_ms = database::now_ms().unwrap_or(0);
                        if let Ok(mut conn) = pool.acquire().await {
                            let _ =
                                database::reconcile_interrupted_jobs(&mut conn, error_msg, now_ms)
                                    .await;
                        }
                    });

                    let processor = match image_pipeline::vips::VipsImageProcessor::new() {
                        Ok(p) => std::sync::Arc::new(p),
                        Err(e) => {
                            let err = StartupError::LibvipsInitFailed(e.to_string());
                            eprintln!("startup failed [{}]: {}", err.code(), err);
                            show_startup_error_dialog(&err);
                            std::process::exit(1);
                        }
                    };
                    let probe_pool = pool.clone();
                    let probe_processor: std::sync::Arc<dyn image_pipeline::ImageProcessor> =
                        std::sync::Arc::clone(&processor)
                            as std::sync::Arc<dyn image_pipeline::ImageProcessor>;
                    let probe_cache_dir = app_cache_dir.clone();
                    let probe_fixture = image_pipeline::derivatives::find_bundled_heic_fixture(
                        app.path().resource_dir().ok().as_deref(),
                    );
                    tauri::async_runtime::spawn(async move {
                        let _ = image_pipeline::derivatives::startup_reconcile_decoder_signature(
                            &probe_pool,
                            probe_processor,
                            probe_fixture,
                            probe_cache_dir,
                            image_pipeline::PROCESSOR_VERSION,
                        )
                        .await;
                    });
                    let derivative_service =
                        std::sync::Arc::new(image_pipeline::derivatives::DerivativeService::new(
                            pool.clone(),
                            app_cache_dir,
                            processor,
                        ));

                    let active_checks = commands::ActiveReachableChecks::default();
                    let watcher_manager = std::sync::Arc::new(watcher::WatcherManager::new_real());
                    let background_coordinator = jobs::BackgroundCoordinator::new(
                        pool.clone(),
                        std::sync::Arc::clone(&active_checks.0),
                    );
                    let app_handle_for_bg = app.handle().clone();
                    background_coordinator.set_notice_callback(std::sync::Arc::new(move || {
                        let _ = app_handle_for_bg.emit("background-status-changed", ());
                    }));
                    let job_manager = std::sync::Arc::new(jobs::JobManager::new_with_deps(
                        pool.clone(),
                        std::sync::Arc::clone(&active_checks.0),
                        Some(std::sync::Arc::clone(&watcher_manager)),
                    ));
                    job_manager
                        .set_background_coordinator(std::sync::Arc::clone(&background_coordinator));
                    let protected_ctx = library::ProtectedContext::from_environment(&app_data_dir);
                    let cache_svc = std::sync::Arc::clone(&derivative_service);
                    tauri::async_runtime::spawn(async move {
                        let _ = cache_svc.backfill_derivative_sizes().await;
                        let _ = cache_svc.evict_if_over_cap(true).await;
                        let mut interval = tokio::time::interval(
                            image_pipeline::derivatives::TOUCH_FLUSH_INTERVAL,
                        );
                        interval.tick().await;
                        loop {
                            interval.tick().await;
                            cache_svc.flush_touches_if_due().await;
                        }
                    });
                    app.manage(protected_ctx);
                    app.manage(pool.clone());
                    app.manage(derivative_service);
                    app.manage(active_checks.clone());
                    app.manage(commands::DialogGuard::default());
                    app.manage(std::sync::Arc::clone(&watcher_manager));
                    app.manage(std::sync::Arc::clone(&job_manager));
                    app.manage(std::sync::Arc::clone(&background_coordinator));
                    if let Err(startup_err) = show_main_window(app.handle()) {
                        eprintln!("startup failed [{}]: {}", startup_err.code(), startup_err);
                        show_startup_error_dialog(&startup_err);
                        std::process::exit(1);
                    }
                    background_coordinator.spawn_loop();
                    database::spawn_search_reconcile(pool.clone());
                    watcher::spawn_watcher_and_scheduler(
                        pool,
                        std::sync::Arc::clone(&active_checks.0),
                        watcher_manager,
                        job_manager,
                    );
                    Ok(())
                }
                Err(startup_err) => {
                    eprintln!("startup failed [{}]: {}", startup_err.code(), startup_err);
                    show_startup_error_dialog(&startup_err);
                    std::process::exit(1);
                }
            }
        });

    match builder.build(tauri::generate_context!()) {
        Ok(app) => {
            app.run(|app_handle, event| {
                if let tauri::RunEvent::Exit = event {
                    if let Some(svc) = app_handle
                        .try_state::<std::sync::Arc<image_pipeline::derivatives::DerivativeService>>()
                    {
                        let svc_clone = std::sync::Arc::clone(svc.inner());
                        tauri::async_runtime::block_on(async move {
                            let _ = svc_clone.flush_touches_now().await;
                        });
                    }
                }
            });
        }
        Err(err) => {
            eprintln!("runtime error [internal]: {err}");
            let description = format!(
                "{}\n\nError code: internal",
                commands::error::fixed_message_for_code("internal")
            );
            let _ = rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Error)
                .set_title("Photos Manager — Error")
                .set_description(description)
                .set_buttons(rfd::MessageButtons::Ok)
                .show();
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use tempfile::tempdir;

    #[test]
    fn test_startup_error_variants_have_unique_codes_and_non_empty_messages() {
        let variants = [
            StartupError::AppDataDirNotUsable("/tmp/bad".into()),
            StartupError::CatalogueOpenFailed("disk error".into()),
            StartupError::PlatformMismatch {
                expected: "unix-bytes".into(),
                found: "windows-utf16le".into(),
            },
            StartupError::LibvipsInitFailed("init error".into()),
            StartupError::MainWindowNotFound,
        ];

        let mut seen_codes = HashSet::new();
        for var in &variants {
            let code = var.code();
            assert!(
                seen_codes.insert(code),
                "Duplicate startup error code: {code}"
            );

            let msg = var.user_message();
            assert!(!msg.is_empty(), "user_message for {code} must not be empty");
            assert!(
                !var.to_string().is_empty(),
                "Display string for {code} must not be empty"
            );

            // Invariant: User messages must not leak variable parameters
            assert!(!msg.contains("/tmp/bad"));
            assert!(!msg.contains("disk error"));
            assert!(!msg.contains("init error"));
        }
    }

    #[tokio::test]
    async fn test_startup_with_unusable_data_folder() {
        let temp = tempdir().expect("tempdir");
        // Create a regular file where the directory is expected
        let regular_file = temp.path().join("file_not_dir");
        std::fs::write(&regular_file, b"i am a file").expect("write file");

        // Attempting startup directly on the regular file
        let res1 = startup_with_path(&regular_file).await;
        match res1 {
            Err(StartupError::AppDataDirNotUsable(_)) => (),
            other => panic!(
                "Expected AppDataDirNotUsable when path is a file, got: {:?}",
                other
            ),
        }

        // Attempting startup in a sub-path under a regular file (fails create_dir_all on both OSes)
        let sub_path = regular_file.join("sub_dir");
        let res2 = startup_with_path(&sub_path).await;
        match res2 {
            Err(StartupError::AppDataDirNotUsable(_)) => (),
            other => panic!(
                "Expected AppDataDirNotUsable when parent is a file, got: {:?}",
                other
            ),
        }
    }

    #[tokio::test]
    async fn test_startup_platform_mismatch() {
        let temp = tempdir().expect("tempdir");
        let db_path = temp.path().join("catalogue.db");

        // Initialize SQLite database and stamp it with the opposite platform encoding
        let pool = database::init_pool(&db_path).await.expect("init_pool");

        let opposite_encoding = if cfg!(windows) {
            "unix-bytes"
        } else {
            "windows-utf16le"
        };

        sqlx::query("UPDATE app_settings SET value_json = ? WHERE key = 'native_path_encoding';")
            .bind(serde_json::to_string(opposite_encoding).unwrap())
            .execute(&pool)
            .await
            .expect("update app_settings");

        drop(pool);

        // Now attempt startup against this database: platform guard must reject with PlatformMismatch
        let res = startup_with_path(temp.path()).await;
        match res {
            Err(StartupError::PlatformMismatch { expected, found }) => {
                assert_eq!(found, opposite_encoding);
                #[cfg(windows)]
                assert_eq!(expected, "windows-utf16le");
                #[cfg(not(windows))]
                assert_eq!(expected, "unix-bytes");
            }
            other => panic!("Expected PlatformMismatch error, got: {:?}", other),
        }
    }
}
