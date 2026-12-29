#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adb;
mod commands;
mod config;
mod logger;
mod monitor;
mod state;
mod suggest;
#[cfg(windows)]
mod win_assoc;

use std::sync::Arc;
use tauri::{Emitter, LogicalSize, Manager};

/// Compact "mini installer" window used when an APK is opened via double-click
/// / "Open with" / file association; the user can expand it to the full window.
/// Compact width is fixed at 480; height starts small and is auto-fitted by
/// the frontend to the actual content (no blank area below the content).
pub const COMPACT_WIDTH: f64 = 480.0;
pub const COMPACT_INITIAL_HEIGHT: f64 = 381.0;
pub const COMPACT_MIN: (f64, f64) = (440.0, 320.0);
pub const COMPACT_HEIGHT_RANGE: (f64, f64) = (320.0, 900.0);
pub const FULL_SIZE: (f64, f64) = (1120.0, 740.0);
pub const FULL_MIN: (f64, f64) = (920.0, 620.0);

/// Resizes / re-centres the main window for the compact or full layout.
pub fn apply_window_mode(app: &tauri::AppHandle, compact: bool) -> Result<(), String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "找不到主窗口".to_string())?;
    let _ = win.unminimize();
    let _ = win.unmaximize();
    if compact {
        win.set_min_size(Some(LogicalSize::<f64>::new(COMPACT_MIN.0, COMPACT_MIN.1)))
            .map_err(|e| format!("调整窗口大小失败：{e}"))?;
        win.set_size(LogicalSize::<f64>::new(COMPACT_WIDTH, COMPACT_INITIAL_HEIGHT))
            .map_err(|e| format!("调整窗口大小失败：{e}"))?;
    } else {
        win.set_min_size(Some(LogicalSize::<f64>::new(FULL_MIN.0, FULL_MIN.1)))
            .map_err(|e| format!("调整窗口大小失败：{e}"))?;
        win.set_size(LogicalSize::<f64>::new(FULL_SIZE.0, FULL_SIZE.1))
            .map_err(|e| format!("调整窗口大小失败：{e}"))?;
    }
    let _ = win.center();
    Ok(())
}

/// Auto-fits the compact window height to the measured content height so the
/// window ends right below the footer (no empty area).
pub fn set_compact_height(app: &tauri::AppHandle, height: f64) -> Result<(), String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "找不到主窗口".to_string())?;
    let h = if height.is_finite() {
        height.round().clamp(COMPACT_HEIGHT_RANGE.0, COMPACT_HEIGHT_RANGE.1)
    } else {
        COMPACT_INITIAL_HEIGHT
    };
    win.set_size(LogicalSize::<f64>::new(COMPACT_WIDTH, h))
        .map_err(|e| format!("调整窗口高度失败：{e}"))?;
    Ok(())
}

/// Inspects an APK/bundle passed on the command line (first launch, "Open
/// with", file association, or a second instance forwarded to this window).
fn open_path_async(handle: tauri::AppHandle, st: Arc<state::AppState>, arg: String) {
    if !(apk_core::supported_extension(&arg) && std::path::Path::new(&arg).is_file()) {
        return;
    }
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
                let _ = handle.emit("apk-inspected", &info);
                // Distinct event for CLI / file-association / second-instance
                // opens: the frontend enters the compact mini-installer layout.
                let _ = handle.emit("apk-external-open", &info);
            }
            Ok(Err(e)) => {
                logger::error(&format!("cli inspect failed: {e}"));
                let _ = handle.emit("apk-error", e);
            }
            Err(e) => logger::error(&format!("cli inspect task failed: {e}")),
        }
    });
}

fn main() {
    logger::info(&format!("APK Installer RS v{} starting", env!("CARGO_PKG_VERSION")));
    let cfg = config::AppConfig::load();
    let shared = Arc::new(state::AppState::new(cfg));

    // Opening an APK while the app is already running forwards the path to the
    // existing window instead of spawning a second instance.
    let shared_for_second = shared.clone();
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(move |app, argv, _cwd| {
            let handle = app.clone();
            let st = shared_for_second.clone();
            if let Some(arg) = argv
                .iter()
                .skip(1)
                .find(|a| apk_core::supported_extension(a) && std::path::Path::new(a).is_file())
                .cloned()
            {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.unminimize();
                    let _ = win.show();
                }
                // Opening an APK by double-click / "Open with" always brings the
                // window back as the compact mini installer.
                if let Err(e) = apply_window_mode(app, true) {
                    logger::error(&format!("compact window resize failed: {e}"));
                }
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.set_focus();
                }
                let _ = app.emit("compact-requested", ());
                open_path_async(handle, st, arg);
            }
        }))
        .manage(shared.clone())
        .setup(move |app| {
            let handle = app.handle().clone();

            // `apk-installer-rs.exe <path>` — open an APK/bundle directly in the
            // compact mini-installer window.
            let launch_arg = std::env::args().skip(1).find(|a| {
                !a.starts_with('-')
                    && apk_core::supported_extension(a)
                    && std::path::Path::new(a).is_file()
            });
            if let Some(arg) = launch_arg {
                if let Err(e) = apply_window_mode(&handle, true) {
                    logger::error(&format!("compact window resize failed: {e}"));
                }
                let _ = handle.emit("compact-requested", ());
                open_path_async(handle.clone(), shared.clone(), arg);
            }

            // The main window starts hidden (visible=false) so it never flashes
            // at the wrong size. The frontend calls ui_ready once its first
            // layout is complete; this timer is only a safety net.
            let fallback_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                // Large split bundles (e.g. WeChat's ~380 MB `.apk.1s` with 6
                // APKs) can take longer than 5s to extract + parse; keep the
                // window hidden until ui_ready, with a 15s safety fallback.
                tokio::time::sleep(std::time::Duration::from_secs(15)).await;
                if let Some(win) = fallback_handle.get_webview_window("main") {
                    if !win.is_visible().unwrap_or(false) {
                        logger::error("frontend did not call ui_ready within 15s; showing window anyway");
                        let _ = win.show();
                        let _ = win.set_focus();
                    }
                }
            });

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
            commands::get_file_association,
            commands::register_file_association,
            commands::unregister_file_association,
            commands::get_launch_mode,
            commands::set_window_mode,
            commands::set_compact_height,
            commands::ui_ready,
        ]);

    builder
        .run(tauri::generate_context!())
        .expect("error while running APK Installer RS");
}
