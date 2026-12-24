#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adb;
mod commands;
mod config;
mod logger;
mod monitor;
mod state;
mod suggest;

use std::sync::Arc;
use tauri::Emitter;

fn main() {
    logger::info(&format!("APK Installer RS v{} starting", env!("CARGO_PKG_VERSION")));
    let cfg = config::AppConfig::load();
    let shared = Arc::new(state::AppState::new(cfg));

    let builder = tauri::Builder::default()
        .manage(shared.clone())
        .setup(move |app| {
            let handle = app.handle().clone();

            // `apk-installer-rs.exe <path>` — open an APK/bundle directly (also
            // the hook a future file-association entry can use).
            if let Some(arg) = std::env::args().skip(1).find(|a| !a.starts_with('-')) {
                if apk_core::supported_extension(&arg) && std::path::Path::new(&arg).is_file() {
                    let handle2 = handle.clone();
                    let st = shared.clone();
                    tauri::async_runtime::spawn(async move {
                        let path_for_task = arg.clone();
                        match tauri::async_runtime::spawn_blocking(move || apk_core::inspect(&path_for_task)).await {
                            Ok(Ok(info)) => {
                                {
                                    let mut inner = st.inner.lock().unwrap();
                                    inner.current_apk = Some(info.clone());
                                    inner.config.last_apk_path = Some(arg.clone());
                                    let _ = inner.config.save();
                                }
                                logger::info(&format!("cli inspected {} ({})", info.package_name, arg));
                                let _ = handle2.emit("apk-inspected", &info);
                            }
                            Ok(Err(e)) => {
                                logger::error(&format!("cli inspect failed: {e}"));
                                let _ = handle2.emit("apk-error", e);
                            }
                            Err(e) => logger::error(&format!("cli inspect task failed: {e}")),
                        }
                    });
                }
            }

            monitor::spawn(handle, shared.clone());
            Ok(())
        })
        .on_window_event(|_window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                // Extracted split APKs live in a per-run temp directory.
                apk_core::cleanup_temp();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_snapshot,
            commands::get_config,
            commands::get_current_apk,
            commands::refresh_devices,
            commands::update_preferences,
            commands::set_last_device,
            commands::set_adb_path,
            commands::download_platform_tools,
            commands::app_meta,
            commands::suggest_ip,
            commands::pick_apk_file,
            commands::pick_adb_file,
            commands::inspect_apk,
            commands::download_apk,
            commands::get_installed_package,
            commands::install_apk,
            commands::cancel_install,
            commands::launch_app,
            commands::pair_device,
            commands::update_record,
            commands::set_record_auto,
            commands::delete_record,
            commands::record_connect,
            commands::record_disconnect,
            commands::connect_manual,
            commands::remember_device,
            commands::open_logs_folder,
            commands::open_config_folder,
            commands::open_url,
            commands::reveal_apk_folder,
            commands::quit_app,
        ]);

    builder
        .run(tauri::generate_context!())
        .expect("error while running APK Installer RS");
}
