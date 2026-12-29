use crate::adb::{self, InstalledPackage};
use crate::config::{now_ms, AppConfig};
use crate::monitor::{self, emit_snapshot_sync, snapshot_now};
use crate::state::{mdns_for_serial, ActionResult, AppState, Snapshot};
use crate::suggest::{self, IpSuggestion, PoolItem};
use apk_core::ApkInfo;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use tokio::sync::mpsc;

type SharedState = Arc<AppState>;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    pub ok: bool,
    pub message: String,
    pub cancelled: bool,
    pub launched: Option<bool>,
    pub output: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
struct InstallLogPayload {
    line: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallStatePayload {
    status: String,
    message: String,
    serial: Option<String>,
    /// 0..=100 when the backend can measure progress, None = indeterminate.
    percent: Option<f64>,
    /// "create" | "upload" | "commit" | "install" | "done" | "error" | "cancelled"
    stage: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DownloadProgress {
    received: u64,
    total: Option<u64>,
    speed_bps: u64,
    percent: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppMeta {
    pub version: String,
    pub config_path: String,
    pub log_dir: String,
    pub adb_path: Option<String>,
    pub adb_version: Option<String>,
}

fn valid_host(host: &str) -> bool {
    let h = host.trim();
    if h.is_empty() || h.len() > 253 || h.starts_with('-') {
        return false;
    }
    if h.parse::<std::net::Ipv4Addr>().is_ok() {
        return true;
    }
    // Allow plain hostnames as well (useful when the user pastes an mDNS name).
    h.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
        && !h.contains("..")
}

fn valid_package(pkg: &str) -> bool {
    !pkg.is_empty()
        && pkg.len() < 256
        && pkg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
}

fn valid_serial(serial: &str) -> bool {
    !serial.is_empty() && !serial.starts_with('-') && serial.len() < 256
}

fn adb_path(state: &AppState) -> Result<PathBuf, String> {
    state
        .inner
        .lock()
        .unwrap()
        .adb_path
        .clone()
        .ok_or_else(|| "未找到 adb.exe，请先在“设置”中指定 adb.exe 路径".to_string())
}

fn clean_host_port(host: &str, port: u16) -> Result<(String, u16), String> {
    let mut h = host.trim().to_string();
    let mut p = port;
    if let Some((a, b)) = h.rsplit_once(':') {
        if let Ok(p2) = b.parse::<u16>() {
            h = a.to_string();
            if p == 0 {
                p = p2;
            }
        }
    }
    let h = h.trim().to_string();
    if !valid_host(&h) {
        return Err("IP 地址格式不正确（例如 192.168.1.25）".into());
    }
    if p == 0 {
        return Err("请输入端口号（无线调试端口为手机“无线调试”页面显示的端口）".into());
    }
    Ok((h, p))
}

// ───────────────────────────── snapshot / settings ─────────────────────────────

#[tauri::command]
pub fn get_snapshot(state: State<'_, SharedState>) -> Snapshot {
    snapshot_now(&state)
}

#[tauri::command]
pub fn get_config(state: State<'_, SharedState>) -> AppConfig {
    state.inner.lock().unwrap().config.clone()
}

#[tauri::command]
pub fn get_current_apk(state: State<'_, SharedState>) -> Option<ApkInfo> {
    state.inner.lock().unwrap().current_apk.clone()
}

#[tauri::command]
pub async fn refresh_devices(app: AppHandle, state: State<'_, SharedState>) -> Result<Snapshot, String> {
    {
        let mut inner = state.inner.lock().unwrap();
        inner.mdns_at = None;
        inner.lan_at = None;
    }
    state.wake.notify_one();
    tokio::time::sleep(Duration::from_millis(500)).await;
    let snap = snapshot_now(&state);
    let _ = emit_snapshot_sync(&app, &state);
    Ok(snap)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreferencesPatch {
    pub theme: Option<String>,
    pub auto_reconnect: Option<bool>,
    pub auto_open_app: Option<bool>,
    pub close_after_launch: Option<bool>,
}

#[tauri::command]
pub async fn update_preferences(
    app: AppHandle,
    state: State<'_, SharedState>,
    patch: PreferencesPatch,
) -> Result<AppConfig, String> {
    let cfg = {
        let mut inner = state.inner.lock().unwrap();
        if let Some(t) = patch.theme {
            let t = match t.as_str() {
                "light" | "dark" | "system" => t,
                _ => return Err("未知主题".into()),
            };
            inner.config.theme = t;
        }
        if let Some(v) = patch.auto_reconnect {
            inner.config.auto_reconnect = v;
            if v {
                // retry soon after re-enabling
                inner.last_auto_attempt.clear();
                inner.auto_failures.clear();
            }
        }
        if let Some(v) = patch.auto_open_app {
            inner.config.auto_open_app = v;
        }
        if let Some(v) = patch.close_after_launch {
            inner.config.close_after_launch = v;
        }
        inner.config.save()?;
        inner.config.clone()
    };
    state.wake.notify_one();
    let _ = emit_snapshot_sync(&app, &state);
    Ok(cfg)
}

#[tauri::command]
pub async fn set_last_device(state: State<'_, SharedState>, serial: Option<String>) -> Result<(), String> {
    let mut inner = state.inner.lock().unwrap();
    inner.config.last_device = serial;
    inner.config.save()
}

#[tauri::command]
pub async fn set_adb_path(
    app: AppHandle,
    state: State<'_, SharedState>,
    path: Option<String>,
) -> Result<ActionResult, String> {
    let cleaned = path.and_then(|p| {
        let t = p.trim().trim_matches('"').to_string();
        if t.is_empty() {
            None
        } else {
            Some(t)
        }
    });
    if let Some(p) = &cleaned {
        let pb = PathBuf::from(p);
        if !pb.is_file() {
            return Ok(ActionResult::err(format!("文件不存在：{p}")));
        }
        let name = pb
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !(name == "adb.exe" || name == "adb") {
            return Ok(ActionResult::err("请选择 adb.exe（platform-tools 目录下）"));
        }
    }
    {
        let mut inner = state.inner.lock().unwrap();
        inner.config.adb_path = cleaned.clone();
        inner.config.save()?;
        // Reset cached ADB information so the monitor re-initialises.
        inner.adb_path = None;
        inner.adb_version = None;
        inner.server_ok = false;
        inner.adb_error = None;
        inner.mdns_at = None;
        inner.details.clear();
        inner.details_at.clear();
        inner.devices.clear();
    }
    monitor::init_adb(&state).await;
    state.wake.notify_one();
    let snap = emit_snapshot_sync(&app, &state);
    if snap.adb.available {
        Ok(ActionResult::ok(format!(
            "已使用 adb {}：{}",
            snap.adb.version.clone().unwrap_or_default(),
            snap.adb.path.clone().unwrap_or_default()
        )))
    } else {
        Ok(ActionResult::err(
            snap.adb
                .error
                .clone()
                .unwrap_or_else(|| "无法使用该 adb".into()),
        ))
    }
}

#[tauri::command]
pub async fn download_platform_tools(app: AppHandle, state: State<'_, SharedState>) -> Result<ActionResult, String> {
    const URL: &str = "https://dl.google.com/android/repository/platform-tools-latest-windows.zip";
    let local = crate::config::local_dir();
    std::fs::create_dir_all(&local).map_err(|e| format!("创建目录失败：{e}"))?;
    let zip_path = local.join("platform-tools.zip");
    let part_path = local.join("platform-tools.zip.part");
    let _ = std::fs::remove_file(&part_path);

    let client = reqwest::Client::builder()
        .user_agent(format!("APKInstallerRS/{}", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(URL)
        .send()
        .await
        .map_err(|e| format!("下载 platform-tools 失败：{e}"))?;
    if !resp.status().is_success() {
        return Err(format!("下载 platform-tools 失败：HTTP {}", resp.status()));
    }
    let total = resp.content_length();
    let mut file = tokio::fs::File::create(&part_path)
        .await
        .map_err(|e| format!("创建下载文件失败：{e}"))?;
    let mut resp = resp;
    let mut received: u64 = 0;
    let start = Instant::now();
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("下载中断：{e}"))?
    {
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("写入下载文件失败：{e}"))?;
        received += chunk.len() as u64;
        if last_emit.elapsed() > Duration::from_millis(180) {
            last_emit = Instant::now();
            let secs = start.elapsed().as_secs_f64().max(0.001);
            let _ = app.emit(
                "adb-download",
                DownloadProgress {
                    received,
                    total,
                    speed_bps: (received as f64 / secs) as u64,
                    percent: total.map(|t| (received as f64 / t as f64 * 100.0).min(100.0)),
                },
            );
        }
    }
    file.flush().await.map_err(|e| e.to_string())?;
    drop(file);
    let _ = std::fs::remove_file(&zip_path);
    std::fs::rename(&part_path, &zip_path).map_err(|e| format!("保存压缩包失败：{e}"))?;
    let _ = app.emit(
        "adb-download",
        DownloadProgress {
            received,
            total: total.or(Some(received)),
            speed_bps: 0,
            percent: Some(100.0),
        },
    );

    // Extract into a fresh staging directory. This keeps repairs safe even if an
    // older app-local adb.exe is still running/locked (we then keep using the
    // fresh directory instead of failing halfway through an overwrite).
    let extract_root = local.join(format!("platform-tools-install-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&extract_root);
    std::fs::create_dir_all(&extract_root).map_err(|e| format!("创建解压目录失败：{e}"))?;
    let target = extract_root.clone();
    let zip_for_task = zip_path.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        let file = std::fs::File::open(&zip_for_task).map_err(|e| format!("打开压缩包失败：{e}"))?;
        let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("解压失败：{e}"))?;
        let mut extracted_adb = false;
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).map_err(|e| format!("解压失败：{e}"))?;
            let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
                continue;
            };
            if rel.file_name().and_then(|n| n.to_str()).map(|n| n.eq_ignore_ascii_case("adb.exe")).unwrap_or(false) {
                extracted_adb = true;
            }
            let out_path = target.join(&rel);
            if entry.is_dir() {
                std::fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
            } else {
                if let Some(parent) = out_path.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                let mut out = std::fs::File::create(&out_path).map_err(|e| e.to_string())?;
                std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
            }
        }
        if !extracted_adb {
            return Err("下载的压缩包中缺少 platform-tools/adb.exe".into());
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
    .inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&extract_root);
    })?;
    let _ = std::fs::remove_file(&zip_path);

    let fresh_dir = extract_root.join("platform-tools");
    let fresh_adb = fresh_dir.join("adb.exe");
    if !fresh_adb.is_file() {
        let _ = std::fs::remove_dir_all(&extract_root);
        return Ok(ActionResult::err("压缩包已下载，但未找到 platform-tools/adb.exe"));
    }
    // Prefer the stable app-local `platform-tools` directory; if an old copy is
    // locked, fall back to the fresh versioned directory.
    let final_dir = local.join("platform-tools");
    let _ = std::fs::remove_dir_all(&final_dir);
    let installed_dir = if std::fs::rename(&fresh_dir, &final_dir).is_ok() {
        let _ = std::fs::remove_dir_all(&extract_root);
        final_dir
    } else {
        fresh_dir
    };
    let adb = installed_dir.join("adb.exe");
    crate::logger::info(&format!("platform-tools installed at {}", adb.to_string_lossy()));
    // Best-effort cleanup of other stale staging directories.
    if let Ok(rd) = std::fs::read_dir(&local) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("platform-tools-install-") && entry.path() != installed_dir {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
    {
        let mut inner = state.inner.lock().unwrap();
        inner.config.adb_path = Some(adb.to_string_lossy().to_string());
        inner.config.save()?;
        inner.adb_path = None;
        inner.adb_version = None;
        inner.server_ok = false;
        inner.adb_error = None;
    }
    monitor::init_adb(&state).await;
    state.wake.notify_one();
    let snap = emit_snapshot_sync(&app, &state);
    if snap.adb.available {
        Ok(ActionResult::ok(format!(
            "platform-tools 已就绪（adb {}）",
            snap.adb.version.clone().unwrap_or_default()
        )))
    } else {
        Ok(ActionResult::err(
            snap.adb.error.unwrap_or_else(|| "platform-tools 安装后仍无法启动 adb".into()),
        ))
    }
}

#[tauri::command]
pub fn app_meta(state: State<'_, SharedState>) -> AppMeta {
    let inner = state.inner.lock().unwrap();
    AppMeta {
        version: env!("CARGO_PKG_VERSION").to_string(),
        config_path: crate::config::config_path().to_string_lossy().to_string(),
        log_dir: crate::config::log_dir().to_string_lossy().to_string(),
        adb_path: inner.adb_path.as_ref().map(|p| p.to_string_lossy().to_string()),
        adb_version: inner.adb_version.clone(),
    }
}

// ───────────────────────────── IP suggestions ─────────────────────────────

#[tauri::command]
pub fn suggest_ip(state: State<'_, SharedState>, input: String) -> Vec<IpSuggestion> {
    let inner = state.inner.lock().unwrap();
    let mut pool: Vec<PoolItem> = Vec::new();

    // 1. Saved history (newest first is not critical; source priority handles order).
    let mut records: Vec<_> = inner.config.devices.iter().collect();
    records.sort_by(|a, b| b.last_connected_at.cmp(&a.last_connected_at));
    for rec in records {
        pool.push(PoolItem {
            ip: rec.host.clone(),
            port: Some(rec.port),
            source: "history",
            title: rec
                .name
                .clone()
                .or_else(|| rec.model.clone())
                .or_else(|| Some(rec.address())),
        });
    }

    // 2. mDNS services reported by adb.
    for m in &inner.mdns {
        if m.kind == "connect" || m.kind == "pair" {
            pool.push(PoolItem {
                ip: m.host.clone(),
                port: Some(m.port),
                source: "mdns",
                title: Some(format!(
                    "{} · {}",
                    m.name,
                    if m.kind == "pair" { "配对服务" } else { "连接服务" }
                )),
            });
        }
    }

    // 3. Currently connected ADB devices.
    for d in &inner.devices {
        if !d.online {
            continue;
        }
        let host = d.host.clone().or_else(|| {
            mdns_for_serial(&inner.mdns, &d.serial).map(|m| m.host.clone())
        });
        let port = d.port.or_else(|| mdns_for_serial(&inner.mdns, &d.serial).map(|m| m.port));
        if let Some(ip) = host {
            let title = inner
                .details
                .get(&d.serial)
                .and_then(|x| x.model.clone())
                .or_else(|| d.model.clone())
                .unwrap_or_else(|| "已连接设备".into());
            pool.push(PoolItem {
                ip,
                port,
                source: "connected",
                title: Some(title),
            });
        }
    }

    // 4. LAN neighbours from the ARP table.
    for ip in &inner.lan.arp_ips {
        pool.push(PoolItem {
            ip: ip.clone(),
            port: None,
            source: "lan",
            title: Some("局域网邻居".into()),
        });
    }

    let out = suggest::suggest(&input, &pool, &inner.lan.subnets, 9);
    #[cfg(debug_assertions)]
    crate::logger::info(&format!(
        "suggest_ip({:?}) -> {} items (pool={}, subnets={})",
        input,
        out.len(),
        pool.len(),
        inner.lan.subnets.len()
    ));
    out
}

// ───────────────────────────── APK picking / inspection ─────────────────────────────

#[tauri::command]
pub async fn pick_apk_file() -> Result<Option<String>, String> {
    let picked = tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("选择 Android 安装包")
            .add_filter(
                "Android 安装包 (*.apk, *.apk.1, *.apk.1s, *.apks, *.xapk, *.apkm)",
                &["apk", "apk.1", "apk.1s", "apks", "xapk", "apkm"],
            )
            .pick_file()
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(picked.map(|p| p.to_string_lossy().to_string()))
}

#[tauri::command]
pub async fn pick_adb_file() -> Result<Option<String>, String> {
    let picked = tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("选择 adb.exe")
            .add_filter("ADB (adb.exe)", &["exe"])
            .pick_file()
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(picked.map(|p| p.to_string_lossy().to_string()))
}

async fn inspect_and_store(
    app: &AppHandle,
    state: &SharedState,
    path: String,
) -> Result<ApkInfo, String> {
    if !apk_core::supported_extension(&path) {
        return Err("仅支持 .apk、.apk.1 / .apk.1s（微信接收文件）、.apks、.xapk、.apkm 文件".into());
    }
    if !std::path::Path::new(&path).is_file() {
        return Err(format!("文件不存在：{path}"));
    }
    let path2 = path.clone();
    let info = tauri::async_runtime::spawn_blocking(move || apk_core::inspect(&path2))
        .await
        .map_err(|e| e.to_string())??;
    {
        let mut inner = state.inner.lock().unwrap();
        inner.current_apk = Some(info.clone());
        inner.config.last_apk_path = Some(path.clone());
        let _ = inner.config.save();
    }
    crate::logger::info(&format!(
        "inspected {} {} ({})",
        info.package_name, info.version_name, path
    ));
    let _ = app.emit("apk-inspected", &info);
    Ok(info)
}

#[tauri::command]
pub async fn inspect_apk(
    app: AppHandle,
    state: State<'_, SharedState>,
    path: String,
) -> Result<ApkInfo, String> {
    let state = state.inner().clone();
    inspect_and_store(&app, &state, path).await
}

#[tauri::command]
pub async fn download_apk(
    app: AppHandle,
    state: State<'_, SharedState>,
    url: String,
) -> Result<ApkInfo, String> {
    let url = url.trim().to_string();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("请输入 http:// 或 https:// 开头的 APK 下载地址".into());
    }
    let dir = crate::config::local_dir().join("downloads");
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建下载目录失败：{e}"))?;
    let final_path = dir.join("NetAPKTemp.apk");
    let part_path = dir.join("NetAPKTemp.apk.part");

    let client = reqwest::Client::builder()
        .user_agent("APKInstallerRS/0.1")
        .connect_timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| e.to_string())?;
    let mut resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("下载失败：{e}"))?;
    if !resp.status().is_success() {
        return Err(format!("下载失败：服务器返回 HTTP {}", resp.status()));
    }
    let total = resp.content_length();
    let mut file = tokio::fs::File::create(&part_path)
        .await
        .map_err(|e| format!("创建下载文件失败：{e}"))?;
    let mut received: u64 = 0;
    let start = Instant::now();
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    while let Some(chunk) = resp.chunk().await.map_err(|e| {
        let _ = std::fs::remove_file(&part_path);
        format!("下载中断：{e}")
    })? {
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("写入下载文件失败：{e}"))?;
        received += chunk.len() as u64;
        if last_emit.elapsed() > Duration::from_millis(150) {
            last_emit = Instant::now();
            let secs = start.elapsed().as_secs_f64().max(0.001);
            let _ = app.emit(
                "download-progress",
                DownloadProgress {
                    received,
                    total,
                    speed_bps: (received as f64 / secs) as u64,
                    percent: total.map(|t| (received as f64 / t as f64 * 100.0).min(100.0)),
                },
            );
        }
    }
    file.flush().await.map_err(|e| e.to_string())?;
    drop(file);
    std::fs::rename(&part_path, &final_path).map_err(|e| format!("保存下载文件失败：{e}"))?;
    let _ = app.emit(
        "download-progress",
        DownloadProgress {
            received,
            total: total.or(Some(received)),
            speed_bps: 0,
            percent: Some(100.0),
        },
    );
    let state = state.inner().clone();
    inspect_and_store(&app, &state, final_path.to_string_lossy().to_string()).await
}

// ───────────────────────────── install / launch ─────────────────────────────

#[tauri::command]
pub async fn get_installed_package(
    state: State<'_, SharedState>,
    serial: String,
    package: String,
) -> Result<Option<InstalledPackage>, String> {
    if !valid_serial(&serial) {
        return Err("设备序列号无效".into());
    }
    if !valid_package(&package) {
        return Err("包名无效".into());
    }
    let adb = adb_path(&state)?;
    adb::installed_package(&adb, &serial, &package).await
}

fn spawn_pipe_reader<R>(mut reader: R, tx: mpsc::UnboundedSender<String>)
where
    R: AsyncRead + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        let mut buf = [0u8; 4096];
        let mut pending: Vec<u8> = Vec::new();
        loop {
            match reader.read(&mut buf).await {
                Ok(0) => break,
                Ok(n) => {
                    pending.extend_from_slice(&buf[..n]);
                    let mut start = 0usize;
                    for i in 0..pending.len() {
                        if pending[i] == b'\n' || pending[i] == b'\r' {
                            if i > start {
                                let line = String::from_utf8_lossy(&pending[start..i]).trim().to_string();
                                if !line.is_empty() {
                                    let _ = tx.send(line);
                                }
                            }
                            start = i + 1;
                        }
                    }
                    if start > 0 {
                        pending.drain(..start);
                    }
                    if pending.len() > 1 << 20 {
                        pending.clear();
                    }
                }
                Err(_) => break,
            }
        }
        if !pending.is_empty() {
            let line = String::from_utf8_lossy(&pending).trim().to_string();
            if !line.is_empty() {
                let _ = tx.send(line);
            }
        }
    });
}

fn pick_failure_message(output: &[String], code: Option<i32>) -> String {
    for line in output.iter().rev() {
        let l = line.trim();
        if l.starts_with("Failure") || l.contains("INSTALL_FAILED") || l.contains("INSTALL_PARSE_FAILED")
        {
            return l.to_string();
        }
    }
    output
        .iter()
        .rev()
        .find(|l| !l.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| format!("adb 安装进程异常退出（退出码 {:?}）", code))
}

fn emit_install_state(
    app: &AppHandle,
    status: &str,
    message: &str,
    serial: Option<&str>,
    percent: Option<f64>,
    stage: Option<&str>,
) {
    let _ = app.emit(
        "install-state",
        InstallStatePayload {
            status: status.to_string(),
            message: message.to_string(),
            serial: serial.map(|s| s.to_string()),
            percent,
            stage: stage.map(|s| s.to_string()),
        },
    );
}

fn record_install_line(app: &AppHandle, state: &SharedState, line: String, output: &mut Vec<String>) {
    let l = line.trim().to_string();
    if l.is_empty() {
        return;
    }
    output.push(l.clone());
    if output.len() > 600 {
        output.remove(0);
    }
    {
        let mut inner = state.inner.lock().unwrap();
        inner.install_logs.push_back(l.clone());
        while inner.install_logs.len() > 300 {
            inner.install_logs.pop_front();
        }
    }
    let _ = app.emit("install-log", InstallLogPayload { line: l });
}

fn fmt_amount(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// Extracts a numeric percentage from adb progress lines such as `[ 42%] /data/local/tmp/x.apk`.
fn parse_install_percent(line: &str) -> Option<f64> {
    let lb = line.find('[')?;
    let rest = &line[lb + 1..];
    let pct = rest.find('%')?;
    let digits: String = rest[..pct]
        .trim()
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    digits.parse::<f64>().ok().map(|v| v.clamp(0.0, 100.0))
}

fn parse_session_id(text: &str) -> Option<String> {
    let start = text.find('[')?;
    let end = text[start + 1..].find(']')? + start + 1;
    let id = text[start + 1..end].trim();
    if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) {
        Some(id.to_string())
    } else {
        None
    }
}

enum SessionAttempt {
    Success,
    Failed(String),
    Cancelled,
    /// The device/session handshake is not usable here (old Android, missing
    /// `pm install-create` support, etc.); caller falls back to `adb install`.
    Unsupported(String),
}

async fn abandon_session(adb: &std::path::Path, serial: &str, session: &str) {
    let out = adb::run(
        adb,
        &["-s", serial, "shell", "pm", "install-abandon", session],
        Duration::from_secs(6),
    )
    .await;
    crate::logger::info(&format!("abandon install session {session}: ok={} {}", out.ok, out.combined()));
}

/// Removes the per-session staging directory on the device (best effort).
async fn cleanup_remote_dir(adb: &std::path::Path, serial: &str, dir: &str) {
    let _ = adb::run(adb, &["-s", serial, "shell", "rm", "-rf", dir], Duration::from_secs(8)).await;
}

fn emit_upload_progress(
    app: &AppHandle,
    serial: &str,
    done: u64,
    total: u64,
    last_pct: &mut i32,
    force: bool,
) {
    let pct = ((done as f64 / total.max(1) as f64) * 85.0).clamp(0.0, 85.0);
    let pi = pct.floor() as i32;
    if force || pi != *last_pct {
        *last_pct = pi;
        emit_install_state(
            app,
            "installing",
            &format!("正在传输安装数据… {} / {}", fmt_amount(done), fmt_amount(total)),
            Some(serial),
            Some(pct),
            Some("upload"),
        );
    }
}

/// Session install with device-side staging:
///   `pm install-create -r -t [-d] -S total`
///   → for each APK: `adb push <local> /data/local/tmp/apk-installer-rs-<session>/<name>`
///     while polling the remote file size (`stat -c %s`) for real upload progress
///   → `pm install-write -S size <session> <name> <remote_path>` (reads the file on
///     the device; no binary data is piped through `adb shell` stdin)
///   → `pm install-commit <session>` → remove the staging directory.
///
/// Why not pipe the APK through `adb shell` stdin on Windows? adb.exe's shell
/// stdin forwarding is not binary-safe / truncates large writes there (verified:
/// a 12.7 MB APK arrived as a corrupt ~1 KB file, causing
/// INSTALL_PARSE_FAILED_NOT_APK at commit). `adb push` uses the sync protocol and
/// transfers the exact bytes; polling the remote size still gives byte-accurate
/// progress measured on the device.
async fn install_via_session(
    app: &AppHandle,
    state: &SharedState,
    adb: &std::path::Path,
    serial: &str,
    files: &[(String, u64, String)],
    total: u64,
    allow_downgrade: bool,
    token: &tokio_util::sync::CancellationToken,
) -> SessionAttempt {
    emit_install_state(
        app,
        "installing",
        "正在创建设备安装会话…",
        Some(serial),
        Some(0.0),
        Some("create"),
    );
    let total_s = total.to_string();
    let mut args: Vec<String> = vec![
        "-s".into(),
        serial.into(),
        "shell".into(),
        "pm".into(),
        "install-create".into(),
        "-r".into(),
        "-t".into(),
    ];
    if allow_downgrade {
        args.push("-d".into());
    }
    args.push("-S".into());
    args.push(total_s);
    let argrefs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let out = adb::run(adb, &argrefs, Duration::from_secs(25)).await;
    let text = out.combined();
    if out.spawn_error.is_some() || out.timed_out {
        return SessionAttempt::Unsupported(if out.timed_out {
            "创建安装会话超时".into()
        } else {
            text
        });
    }
    let Some(session) = parse_session_id(&text) else {
        return SessionAttempt::Unsupported(text.trim().to_string());
    };
    if token.is_cancelled() {
        abandon_session(adb, serial, &session).await;
        return SessionAttempt::Cancelled;
    }
    {
        let mut sink = Vec::new();
        for l in text.lines() {
            record_install_line(app, state, l.to_string(), &mut sink);
        }
    }
    crate::logger::info(&format!(
        "install session {session} created: {} file(s), {total} bytes, downgrade={allow_downgrade}",
        files.len()
    ));

    let remote_dir = format!("/data/local/tmp/apk-installer-rs-{session}");
    let mk = adb::run(
        adb,
        &["-s", serial, "shell", "mkdir", "-p", &remote_dir],
        Duration::from_secs(8),
    )
    .await;
    if !(mk.ok && !mk.timed_out) {
        abandon_session(adb, serial, &session).await;
        return SessionAttempt::Failed(format!(
            "无法在设备上创建临时目录：{}",
            mk.combined().lines().next().unwrap_or("未知错误")
        ));
    }

    let mut uploaded: u64 = 0;
    let mut last_pct: i32 = -1;
    for (path, size, name) in files.iter() {
        if token.is_cancelled() {
            cleanup_remote_dir(adb, serial, &remote_dir).await;
            abandon_session(adb, serial, &session).await;
            return SessionAttempt::Cancelled;
        }
        let remote_path = format!("{remote_dir}/{name}");
        let size_s = size.to_string();

        // 1) adb push (binary-safe sync protocol) with remote-size polling.
        let mut cmd = Command::new(adb);
        cmd.args(["-s", serial, "push", path, &remote_path]);
        cmd.stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000);
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                cleanup_remote_dir(adb, serial, &remote_dir).await;
                abandon_session(adb, serial, &session).await;
                return SessionAttempt::Failed(format!("无法启动 adb：{e}"));
            }
        };
        let (tx, mut rx) = mpsc::unbounded_channel::<String>();
        if let Some(o) = child.stdout.take() {
            spawn_pipe_reader(o, tx.clone());
        }
        if let Some(e) = child.stderr.take() {
            spawn_pipe_reader(e, tx.clone());
        }
        drop(tx);

        let mut output: Vec<String> = Vec::new();
        let mut rx_open = true;
        let mut cancelled = false;
        let mut status: Option<std::process::ExitStatus> = None;
        let mut drain_deadline: Option<Instant> = None;
        let deadline = Instant::now() + Duration::from_secs(1800);
        loop {
            if status.is_some() && (!rx_open || drain_deadline.map(|d| Instant::now() >= d).unwrap_or(false)) {
                break;
            }
            if Instant::now() >= deadline {
                break;
            }
            tokio::select! {
                _ = token.cancelled(), if status.is_none() => {
                    cancelled = true;
                    let _ = child.start_kill();
                    let _ = tokio::time::timeout(Duration::from_secs(3), child.wait()).await;
                    break;
                }
                st = child.wait(), if status.is_none() => {
                    match st {
                        Ok(s) => {
                            status = Some(s);
                            drain_deadline = Some(Instant::now() + Duration::from_millis(400));
                        }
                        Err(e) => {
                            output.push(format!("等待 adb push 进程失败：{e}"));
                            break;
                        }
                    }
                }
                line = rx.recv(), if rx_open => {
                    match line {
                        Some(l) => record_install_line(app, state, l, &mut output),
                        None => rx_open = false,
                    }
                }
                _ = tokio::time::sleep(Duration::from_millis(85)), if status.is_none() => {
                    // Poll how many bytes have actually landed on the device.
                    let st = adb::run(
                        adb,
                        &["-s", serial, "shell", "stat", "-c", "%s", &remote_path],
                        Duration::from_millis(1500),
                    )
                    .await;
                    if st.ok && !st.timed_out {
                        if let Ok(sz) = st.stdout.trim().parse::<u64>() {
                            let cur = sz.min(*size);
                            emit_upload_progress(app, serial, uploaded + cur, total, &mut last_pct, false);
                        }
                    }
                }
            }
        }
        if cancelled {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(Duration::from_secs(3), child.wait()).await;
            cleanup_remote_dir(adb, serial, &remote_dir).await;
            abandon_session(adb, serial, &session).await;
            return SessionAttempt::Cancelled;
        }
        if status.is_none() {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(Duration::from_secs(3), child.wait()).await;
            cleanup_remote_dir(adb, serial, &remote_dir).await;
            abandon_session(adb, serial, &session).await;
            return SessionAttempt::Failed("推送安装包超时（设备长时间未接收数据）".into());
        }
        let code = status.and_then(|s| s.code());
        if !status.map(|s| s.success()).unwrap_or(false) {
            let why = pick_failure_message(&output, code);
            cleanup_remote_dir(adb, serial, &remote_dir).await;
            abandon_session(adb, serial, &session).await;
            return SessionAttempt::Failed(format!("推送 {} 到设备失败：{}", name, why));
        }
        uploaded += *size;
        emit_upload_progress(app, serial, uploaded, total, &mut last_pct, true);

        // 2) pm install-write reads the already-pushed device-side file.
        let out = adb::run(
            adb,
            &[
                "-s", serial, "shell", "pm", "install-write", "-S", &size_s, &session, name, &remote_path,
            ],
            Duration::from_secs(180),
        )
        .await;
        let text = out.combined();
        let mut lines: Vec<String> = Vec::new();
        for l in text.lines() {
            record_install_line(app, state, l.to_string(), &mut lines);
        }
        if out.timed_out {
            cleanup_remote_dir(adb, serial, &remote_dir).await;
            abandon_session(adb, serial, &session).await;
            return SessionAttempt::Failed(format!("设备处理 {} 超时", name));
        }
        let lower = text.to_ascii_lowercase();
        let reported_success = lower
            .lines()
            .any(|l| l.trim() == "success" || l.trim().starts_with("success:"));
        if !(out.ok && reported_success && !lower.contains("failure") && !lower.contains("error")) {
            let why = pick_failure_message(&lines, out.code);
            cleanup_remote_dir(adb, serial, &remote_dir).await;
            abandon_session(adb, serial, &session).await;
            return SessionAttempt::Failed(format!("写入 {} 失败：{}", name, why));
        }
    }

    emit_install_state(
        app,
        "installing",
        "正在完成安装（系统校验与优化）…",
        Some(serial),
        Some(90.0),
        Some("commit"),
    );
    let out = adb::run(
        adb,
        &["-s", serial, "shell", "pm", "install-commit", &session],
        Duration::from_secs(240),
    )
    .await;
    let text = out.combined();
    let mut lines: Vec<String> = Vec::new();
    for l in text.lines() {
        record_install_line(app, state, l.to_string(), &mut lines);
    }
    cleanup_remote_dir(adb, serial, &remote_dir).await;
    if out.timed_out {
        return SessionAttempt::Failed("等待系统完成安装超时（安装会话可能仍在处理，请稍后在设备上确认）".into());
    }
    let lower = text.to_ascii_lowercase();
    if out.ok && lower.contains("success") && !lower.contains("failure") {
        SessionAttempt::Success
    } else {
        SessionAttempt::Failed(pick_failure_message(&lines, out.code))
    }
}

/// Classic `adb install` / `adb install-multiple` streaming path used when the
/// device does not support `pm install-create` sessions. Parses `[ 42%]` style
/// progress lines when adb prints them; otherwise progress stays indeterminate.
async fn install_via_stream(
    app: &AppHandle,
    state: &SharedState,
    adb: &std::path::Path,
    serial: &str,
    files: &[(String, u64, String)],
    allow_downgrade: bool,
    token: &tokio_util::sync::CancellationToken,
) -> (bool, bool, Vec<String>) {
    emit_install_state(
        app,
        "installing",
        "正在通过 adb install 安装…",
        Some(serial),
        None,
        Some("install"),
    );
    let multiple = files.len() > 1;
    let mut cmd = Command::new(adb);
    cmd.arg("-s").arg(serial).arg(if multiple { "install-multiple" } else { "install" });
    cmd.args(["-r", "-t"]);
    if allow_downgrade {
        cmd.arg("-d");
    }
    for (path, _, _) in files {
        cmd.arg(path);
    }
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return (false, false, vec![format!("无法启动 adb：{e}")]);
        }
    };
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    if let Some(o) = stdout {
        spawn_pipe_reader(o, tx.clone());
    }
    if let Some(e) = stderr {
        spawn_pipe_reader(e, tx.clone());
    }
    drop(tx);

    let mut rx_open = true;
    let mut cancelled = false;
    let mut status: Option<std::process::ExitStatus> = None;
    let mut output: Vec<String> = Vec::new();
    let mut drain_deadline: Option<Instant> = None;

    loop {
        if status.is_some() {
            if !rx_open {
                break;
            }
            if drain_deadline.map(|d| Instant::now() >= d).unwrap_or(false) {
                break;
            }
        }
        tokio::select! {
            _ = token.cancelled(), if status.is_none() => {
                cancelled = true;
                let _ = child.start_kill();
                if let Ok(st) = child.wait().await { status = Some(st); }
                drain_deadline = Some(Instant::now() + Duration::from_millis(400));
            }
            st = child.wait(), if status.is_none() => {
                match st {
                    Ok(s) => status = Some(s),
                    Err(e) => {
                        output.push(format!("等待 adb 进程失败：{e}"));
                        break;
                    }
                }
                drain_deadline = Some(Instant::now() + Duration::from_millis(500));
            }
            line = rx.recv(), if rx_open => {
                match line {
                    Some(l) => {
                        if let Some(p) = parse_install_percent(&l) {
                            emit_install_state(app, "installing", "正在安装…", Some(serial), Some(p), Some("install"));
                        }
                        record_install_line(app, state, l, &mut output);
                    }
                    None => { rx_open = false; }
                }
            }
        }
    }

    let exit_ok = status.map(|s| s.success()).unwrap_or(false);
    let joined = output.join("\n").to_ascii_lowercase();
    let reported_success = joined.lines().any(|l| l.trim() == "success");
    let success = !cancelled && exit_ok && reported_success && !joined.contains("failure");
    (success, cancelled, output)
}

#[tauri::command]
pub async fn install_apk(
    app: AppHandle,
    state: State<'_, SharedState>,
    serial: String,
) -> Result<InstallResult, String> {
    let state = state.inner().clone();
    if !valid_serial(&serial) {
        return Err("设备序列号无效".into());
    }
    let (adb, apk, token) = {
        let mut inner = state.inner.lock().unwrap();
        if inner.installing {
            return Err("已有安装任务正在进行，请稍候".into());
        }
        let Some(adb) = inner.adb_path.clone() else {
            return Err("未找到 adb.exe，请先在“设置”中指定路径".into());
        };
        let Some(apk) = inner.current_apk.clone() else {
            return Err("尚未选择安装包".into());
        };
        if !inner.devices.iter().any(|d| d.serial == serial && d.online) {
            return Err("所选设备当前不在线，请刷新设备列表后重试".into());
        }
        if !std::path::Path::new(&apk.base_path).is_file() {
            return Err("安装包临时文件已不存在，请重新选择安装包".into());
        }
        let token = tokio_util::sync::CancellationToken::new();
        *state.install_cancel.lock().unwrap() = Some(token.clone());
        inner.installing = true;
        inner.install_logs.clear();
        inner.config.last_device = Some(serial.clone());
        let _ = inner.config.save();
        (adb, apk, token)
    };
    let adb_path = std::path::PathBuf::from(&adb);

    emit_install_state(&app, "installing", "正在准备安装…", Some(&serial), Some(0.0), Some("create"));

    // Build the file list: base first, then splits with unique session names.
    let mut files: Vec<(String, u64, String)> = Vec::new();
    let base_size = std::fs::metadata(&apk.base_path).map(|m| m.len()).unwrap_or(0);
    files.push((apk.base_path.clone(), base_size, "base.apk".to_string()));
    for (i, s) in apk.splits.iter().enumerate() {
        if !std::path::Path::new(&s.path).is_file() {
            let msg = format!("分包文件已不存在：{}", s.name);
            finish_install_state(&app, &state, "error", &msg, Some(&serial), None, Some("error"));
            return Ok(InstallResult { ok: false, message: msg, cancelled: false, launched: None, output: Vec::new() });
        }
        let sz = std::fs::metadata(&s.path).map(|m| m.len()).unwrap_or(0);
        files.push((s.path.clone(), sz, format!("split_{i}.apk")));
    }
    let total: u64 = files.iter().map(|f| f.1).sum();

    // Allow a downgrade only when the device already has a *higher* versionCode
    // than the package being installed (adb needs `-d`, otherwise it refuses).
    let installed = adb::installed_package(&adb_path, &serial, &apk.package_name).await.ok().flatten();
    let allow_downgrade = installed.as_ref().map(|i| i.version_code > apk.version_code).unwrap_or(false);

    let attempt = install_via_session(&app, &state, &adb_path, &serial, &files, total, allow_downgrade, &token).await;
    let (success, cancelled, message, output) = match attempt {
        SessionAttempt::Success => (true, false, "安装成功".to_string(), Vec::new()),
        SessionAttempt::Cancelled => (false, true, "已取消安装".to_string(), Vec::new()),
        SessionAttempt::Failed(msg) => (false, false, msg.clone(), vec![msg]),
        SessionAttempt::Unsupported(reason) => {
            crate::logger::info(&format!(
                "pm session install unavailable ({}), falling back to adb install",
                reason.lines().next().unwrap_or("").trim()
            ));
            let (ok, cancelled, output) = install_via_stream(&app, &state, &adb_path, &serial, &files, allow_downgrade, &token).await;
            let message = if cancelled {
                "已取消安装".to_string()
            } else if ok {
                "安装成功".to_string()
            } else {
                pick_failure_message(&output, None)
            };
            (ok, cancelled, message, output)
        }
    };
    crate::logger::info(&format!(
        "install {} to {}: {} ({})",
        apk.package_name,
        serial,
        if success { "ok" } else if cancelled { "cancelled" } else { "failed" },
        message
    ));

    let (auto_open, close_after) = {
        let inner = state.inner.lock().unwrap();
        (inner.config.auto_open_app, inner.config.close_after_launch)
    };

    let mut launched: Option<bool> = None;
    if success {
        // Refresh installed state / clear logs first, bar reaches 100%.
        finish_install_state(&app, &state, "success", &message, Some(&serial), Some(100.0), Some("done"));
        if auto_open {
            if let Some(component) = apk.launchable_activity.clone() {
                tokio::time::sleep(Duration::from_millis(1000)).await;
                let (ok, text) = adb::launch_component(&adb_path, &serial, &component).await;
                launched = Some(ok);
                crate::logger::info(&format!(
                    "auto launch {}: ok={} {}",
                    component,
                    ok,
                    text.lines().next().unwrap_or("")
                ));
                if ok && close_after {
                    let app2 = app.clone();
                    tauri::async_runtime::spawn(async move {
                        tokio::time::sleep(Duration::from_secs(5)).await;
                        crate::logger::info("auto closing installer after launch");
                        app2.exit(0);
                    });
                }
            }
        }
    } else {
        let status = if cancelled { "cancelled" } else { "error" };
        finish_install_state(&app, &state, status, &message, Some(&serial), None, Some(status));
    }

    Ok(InstallResult {
        ok: success,
        message,
        cancelled,
        launched,
        output,
    })
}

fn finish_install_state(
    app: &AppHandle,
    state: &SharedState,
    status: &str,
    message: &str,
    serial: Option<&str>,
    percent: Option<f64>,
    stage: Option<&str>,
) {
    {
        let mut inner = state.inner.lock().unwrap();
        inner.installing = false;
        *state.install_cancel.lock().unwrap() = None;
    }
    emit_install_state(app, status, message, serial, percent, stage);
}

#[tauri::command]
pub fn cancel_install(state: State<'_, SharedState>) -> bool {
    if let Some(token) = state.install_cancel.lock().unwrap().as_ref() {
        token.cancel();
        true
    } else {
        false
    }
}

#[tauri::command]
pub async fn launch_app(
    state: State<'_, SharedState>,
    serial: String,
    package: String,
    component: Option<String>,
) -> Result<ActionResult, String> {
    if !valid_serial(&serial) {
        return Err("设备序列号无效".into());
    }
    if !valid_package(&package) {
        return Err("包名无效".into());
    }
    let adb = adb_path(&state)?;
    let (ok, text) = if let Some(comp) = component.filter(|c| !c.trim().is_empty()) {
        adb::launch_component(&adb, &serial, comp.trim()).await
    } else {
        let out = adb::run(
            &adb,
            &[
                "-s",
                &serial,
                "shell",
                "monkey",
                "-p",
                &package,
                "-c",
                "android.intent.category.LAUNCHER",
                "1",
            ],
            Duration::from_secs(8),
        )
        .await;
        let t = out.combined();
        let lower = t.to_ascii_lowercase();
        (
            !out.timed_out && out.ok && !lower.contains("no activities found") && !lower.contains("error"),
            t,
        )
    };
    if ok {
        Ok(ActionResult::ok("已发送启动请求"))
    } else {
        Ok(ActionResult::err(format!(
            "启动失败：{}",
            text.lines().next().unwrap_or("未知错误")
        )))
    }
}

// ───────────────────────────── wireless devices ─────────────────────────────

#[tauri::command]
pub async fn pair_device(
    state: State<'_, SharedState>,
    host: String,
    port: u16,
    code: String,
) -> Result<ActionResult, String> {
    let (host, port) = clean_host_port(&host, port)?;
    let code = code.trim().to_string();
    if code.len() != 6 || !code.chars().all(|c| c.is_ascii_digit()) {
        return Err("配对码应为手机上显示的 6 位数字".into());
    }
    let adb = adb_path(&state)?;
    let (ok, msg) = adb::pair(&adb, &host, port, &code).await;
    crate::logger::info(&format!("adb pair {host}:{port}: ok={ok} {msg}"));
    if ok {
        Ok(ActionResult::ok(format!("配对成功：{host}:{port}")))
    } else {
        Ok(ActionResult::err(msg))
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateRecordArgs {
    pub id: String,
    pub host: String,
    pub port: u16,
    pub name: Option<String>,
    pub auto_connect: bool,
}

#[tauri::command]
pub async fn update_record(
    app: AppHandle,
    state: State<'_, SharedState>,
    args: UpdateRecordArgs,
) -> Result<ActionResult, String> {
    let state = state.inner().clone();
    let (host, port) = clean_host_port(&args.host, args.port)?;
    let UpdateRecordArgs { id, name, auto_connect, .. } = args;
    let cleaned_name = name.and_then(|n| {
        let t = n.trim().to_string();
        if t.is_empty() {
            None
        } else {
            Some(t)
        }
    });
    let endpoint_changed = {
        let mut inner = state.inner.lock().unwrap();
        if inner.config.devices.iter().any(|r| r.id != id && r.host == host && r.port == port) {
            return Ok(ActionResult::err(format!(
                "{host}:{port} 已在设备记录中，请直接编辑对应的那条记录"
            )));
        }
        let Some(rec) = inner.config.devices.iter_mut().find(|r| r.id == id) else {
            return Ok(ActionResult::err("设备记录不存在（可能已被删除）"));
        };
        let changed = rec.host != host || rec.port != port;
        rec.host = host.clone();
        rec.port = port;
        rec.name = cleaned_name;
        rec.auto_connect = auto_connect;
        if changed {
            rec.serial = None;
            rec.mdns_name = None;
            rec.paused = false;
            rec.status = "unknown".into();
            rec.last_error = None;
            rec.message = Some("尚未连接".into());
            rec.model = None;
            rec.android_version = None;
        }
        inner.config.save()?;
        inner.last_auto_attempt.remove(&id);
        inner.auto_failures.remove(&id);
        changed
    };

    if endpoint_changed {
        // Try the edited endpoint right away so the status reflects reality.
        let res = monitor::connect_record(&app, &state, &id, true).await;
        let mut res = res;
        res.record_id = Some(id);
        Ok(res)
    } else {
        state.wake.notify_one();
        let _ = emit_snapshot_sync(&app, &state);
        Ok(ActionResult {
            ok: true,
            message: "已保存设备设置".into(),
            record_id: Some(id),
            serial: None,
        })
    }
}

#[tauri::command]
pub async fn set_record_auto(
    app: AppHandle,
    state: State<'_, SharedState>,
    id: String,
    auto_connect: bool,
) -> Result<ActionResult, String> {
    let state = state.inner().clone();
    {
        let mut inner = state.inner.lock().unwrap();
        let Some(rec) = inner.config.devices.iter_mut().find(|r| r.id == id) else {
            return Ok(ActionResult::err("设备记录不存在"));
        };
        rec.auto_connect = auto_connect;
        if auto_connect {
            // Turning auto-reconnect back on also resumes a manually paused record.
            rec.paused = false;
            if rec.status == "failed" {
                rec.status = "offline".into();
                rec.last_error = None;
                rec.message = Some("等待自动重连".into());
            }
        }
        inner.config.save()?;
        if auto_connect {
            inner.last_auto_attempt.remove(&id);
            inner.auto_failures.remove(&id);
        }
    }
    state.wake.notify_one();
    let _ = emit_snapshot_sync(&app, &state);
    Ok(ActionResult {
        ok: true,
        message: if auto_connect { "已开启自动重连".into() } else { "已关闭自动重连".into() },
        record_id: Some(id),
        serial: None,
    })
}

#[tauri::command]
pub async fn delete_record(
    app: AppHandle,
    state: State<'_, SharedState>,
    id: String,
) -> Result<ActionResult, String> {
    let state = state.inner().clone();
    let (targets, adb) = {
        let mut inner = state.inner.lock().unwrap();
        let Some(pos) = inner.config.devices.iter().position(|r| r.id == id) else {
            return Ok(ActionResult::err("设备记录不存在"));
        };
        // Collect every transport that belongs to this record before removing it.
        let devices = inner.devices.clone();
        let mdns = inner.mdns.clone();
        let mut targets: Vec<String> = devices
            .iter()
            .filter(|d| crate::state::record_matches_any(&inner.config.devices[pos], d, &mdns))
            .map(|d| d.serial.clone())
            .collect();
        let rec = inner.config.devices.remove(pos);
        if let Some(s) = &rec.serial {
            if !targets.contains(s) {
                targets.push(s.clone());
            }
        }
        if !targets.contains(&rec.address()) {
            targets.push(rec.address());
        }
        // Do not cut a transport that is still owned by another saved record.
        targets.retain(|t| {
            !inner.config.devices.iter().any(|r| {
                r.serial.as_deref() == Some(t.as_str())
                    || crate::state::record_matches_any(r, &crate::adb::DeviceInfo { serial: t.clone(), ..Default::default() }, &mdns)
            })
        });
        inner.connecting.remove(&id);
        inner.connecting_message.remove(&id);
        inner.last_auto_attempt.remove(&id);
        inner.auto_failures.remove(&id);
        let _ = inner.config.save();
        (targets, inner.adb_path.clone())
    };
    if let Some(adb) = adb {
        for target in &targets {
            let _ = adb::disconnect(&adb, target).await;
        }
    }
    state.wake.notify_one();
    let _ = emit_snapshot_sync(&app, &state);
    Ok(ActionResult {
        ok: true,
        message: "已删除设备记录".into(),
        record_id: Some(id),
        serial: None,
    })
}

#[tauri::command]
pub async fn record_connect(
    app: AppHandle,
    state: State<'_, SharedState>,
    id: String,
) -> Result<ActionResult, String> {
    let state = state.inner().clone();
    Ok(monitor::connect_record(&app, &state, &id, true).await)
}

#[tauri::command]
pub async fn record_disconnect(
    app: AppHandle,
    state: State<'_, SharedState>,
    id: String,
) -> Result<ActionResult, String> {
    let state = state.inner().clone();
    let (adb, targets, matched_serials) = {
        let mut inner = state.inner.lock().unwrap();
        let devices = inner.devices.clone();
        let mdns = inner.mdns.clone();
        let Some(pos) = inner.config.devices.iter().position(|r| r.id == id) else {
            return Ok(ActionResult::err("设备记录不存在"));
        };
        let addr = inner.config.devices[pos].address();
        // The same phone can be connected through two transports (mDNS serial
        // and explicit ip:port). Disconnect every transport that belongs to
        // this record so "断开" really means disconnected.
        let matched: Vec<String> = devices
            .iter()
            .filter(|d| crate::state::record_matches_any(&inner.config.devices[pos], d, &mdns))
            .map(|d| d.serial.clone())
            .collect();
        // adb disconnect accepts either "ip:port" or an mDNS transport serial
        // (e.g. "adb-xxxx._adb-tls-connect._tcp"); disconnect each one.
        let mut targets: Vec<String> = matched.clone();
        if !targets.contains(&addr) {
            targets.push(addr.clone());
        }
        let rec = &mut inner.config.devices[pos];
        rec.paused = true;
        rec.status = "offline".into();
        rec.message = Some("已手动断开，自动重连已暂停".into());
        rec.last_error = None;
        let _ = inner.config.save();
        (inner.adb_path.clone(), targets, matched)
    };
    if let Some(adb) = adb {
        for target in &targets {
            let _ = adb::disconnect(&adb, target).await;
        }
    }
    // Let the monitor see the change promptly.
    {
        let mut inner = state.inner.lock().unwrap();
        for dev in inner.devices.iter_mut() {
            if matched_serials.contains(&dev.serial) || targets.contains(&dev.serial) {
                dev.online = false;
                dev.state = "offline".into();
            }
        }
    }
    state.wake.notify_one();
    let _ = emit_snapshot_sync(&app, &state);
    Ok(ActionResult {
        ok: true,
        message: "已断开，自动重连已暂停".into(),
        record_id: Some(id),
        serial: None,
    })
}

#[tauri::command]
pub async fn connect_manual(
    app: AppHandle,
    state: State<'_, SharedState>,
    host: String,
    port: u16,
    name: Option<String>,
) -> Result<ActionResult, String> {
    let state = state.inner().clone();
    let (host, port) = match clean_host_port(&host, port) {
        Ok(v) => v,
        Err(e) => return Ok(ActionResult::err(e)),
    };
    if adb_path(&state).is_err() {
        return Ok(ActionResult::err(
            "未找到 adb.exe，请先在“设置”中指定 adb.exe 路径，或下载 platform-tools。",
        ));
    }
    let id = {
        let mut inner = state.inner.lock().unwrap();
        // If this host:port exists, reuse the record. Also reuse a record that
        // was discovered via mDNS for the same host (port may change).
        let existing = inner
            .config
            .devices
            .iter()
            .find(|r| r.host == host && r.port == port)
            .map(|r| r.id.clone())
            .or_else(|| {
                inner
                    .config
                    .devices
                    .iter()
                    .find(|r| r.host == host && r.mdns_name.is_some())
                    .map(|r| r.id.clone())
            });
        let id = match existing {
            Some(id) => {
                if let Some(rec) = inner.config.devices.iter_mut().find(|r| r.id == id) {
                    rec.port = port;
                    if let Some(n) = name.clone() {
                        let n = n.trim().to_string();
                        if !n.is_empty() {
                            rec.name = Some(n);
                        }
                    }
                }
                id
            }
            None => monitor::upsert_record_locked(&mut inner, &host, port, name, None)?,
        };
        if let Some(rec) = inner.config.devices.iter_mut().find(|r| r.id == id) {
            rec.paused = false;
        }
        inner.last_auto_attempt.remove(&id);
        inner.auto_failures.remove(&id);
        inner.config.save()?;
        id
    };
    let mut res = monitor::connect_record(&app, &state, &id, true).await;
    res.record_id = Some(id);
    Ok(res)
}

/// Remembers an already-connected (usually mDNS-discovered) wireless device so
/// it gets its own status card and auto-reconnect entry.
#[tauri::command]
pub async fn remember_device(
    app: AppHandle,
    state: State<'_, SharedState>,
    serial: String,
) -> Result<ActionResult, String> {
    let state = state.inner().clone();
    let id = {
        let mut inner = state.inner.lock().unwrap();
        let Some(dev) = inner.devices.iter().find(|d| d.serial == serial).cloned() else {
            return Ok(ActionResult::err("设备不在当前 ADB 设备列表中"));
        };
        if !dev.wireless {
            return Ok(ActionResult::err("只有无线调试设备需要保存为无线记录（USB 设备会自动识别）"));
        }
        if let Some(rec) = inner
            .config
            .devices
            .iter()
            .find(|r| crate::state::record_matches_any(r, &dev, &inner.mdns))
        {
            return Ok(ActionResult {
                ok: true,
                message: "该设备已在无线设备记录中".into(),
                record_id: Some(rec.id.clone()),
                serial: Some(serial),
            });
        }
        let mdns = mdns_for_serial(&inner.mdns, &dev.serial).cloned();
        let host = dev.host.clone().or_else(|| mdns.as_ref().map(|m| m.host.clone()));
        let port = dev.port.or_else(|| mdns.as_ref().map(|m| m.port));
        let (Some(host), Some(port)) = (host, port) else {
            return Ok(ActionResult::err(
                "无法确定该设备的 IP 与端口。请在手机“无线调试”页面查看 IP 地址和端口，然后用“添加设备”手动填写。",
            ));
        };
        if let Some(other) = inner
            .config
            .devices
            .iter()
            .find(|r| r.host == host && r.port == port)
        {
            return Ok(ActionResult {
                ok: true,
                message: "该地址已在无线设备记录中".into(),
                record_id: Some(other.id.clone()),
                serial: Some(serial),
            });
        }
        let name = None;
        let id = monitor::upsert_record_locked(
            &mut inner,
            &host,
            port,
            name,
            mdns.as_ref().map(|m| m.name.clone()),
        )?;
        let details = inner.details.get(&dev.serial).cloned();
        let now = now_ms();
        if let Some(rec) = inner.config.devices.iter_mut().find(|r| r.id == id) {
            rec.serial = Some(dev.serial.clone());
            rec.status = if dev.online { "online".into() } else { "offline".into() };
            rec.paused = false;
            rec.model = details
                .as_ref()
                .and_then(|d| d.model.clone())
                .or_else(|| dev.model.clone());
            rec.android_version = details.and_then(|d| d.android_version.clone());
            if dev.online {
                rec.last_connected_at = Some(now);
                rec.last_seen_at = Some(now);
            }
            rec.message = None;
            rec.last_error = None;
        }
        let _ = inner.config.save();
        id
    };
    state.wake.notify_one();
    let _ = emit_snapshot_sync(&app, &state);
    Ok(ActionResult {
        ok: true,
        message: "已保存到“已保存的无线设备”，之后会自动重连".into(),
        record_id: Some(id),
        serial: Some(serial),
    })
}

// ───────────────────────────── misc OS helpers ─────────────────────────────

#[tauri::command]
pub fn open_logs_folder() -> Result<(), String> {
    let dir = crate::config::log_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::process::Command::new("explorer.exe")
        .arg(dir)
        .spawn()
        .map_err(|e| format!("无法打开日志目录：{e}"))?;
    Ok(())
}

#[tauri::command]
pub fn open_config_folder() -> Result<(), String> {
    let dir = crate::config::data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::process::Command::new("explorer.exe")
        .arg(dir)
        .spawn()
        .map_err(|e| format!("无法打开配置目录：{e}"))?;
    Ok(())
}

#[tauri::command]
pub fn open_url(url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("仅支持打开 http/https 链接".into());
    }
    std::process::Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", &url])
        .spawn()
        .map_err(|e| format!("无法打开链接：{e}"))?;
    Ok(())
}

#[tauri::command]
pub fn reveal_apk_folder(path: String) -> Result<(), String> {
    let p = std::path::Path::new(&path);
    if !p.exists() {
        return Err("文件已不存在".into());
    }
    let mut cmd = std::process::Command::new("explorer.exe");
    if p.is_file() {
        cmd.arg(format!("/select,{}", p.display()));
    } else {
        cmd.arg(p);
    }
    cmd.spawn().map_err(|e| format!("无法打开所在文件夹：{e}"))?;
    Ok(())
}

#[tauri::command]
pub fn quit_app(app: AppHandle, state: State<'_, SharedState>) {
    {
        let mut inner = state.inner.lock().unwrap();
        inner.shutting_down = true;
    }
    apk_core::cleanup_temp();
    app.exit(0);
}

// ───────────────────────────── file associations ─────────────────────────────

#[tauri::command]
pub fn get_file_association() -> Result<crate::win_assoc::FileAssocStatus, String> {
    Ok(crate::win_assoc::status())
}

#[tauri::command]
pub fn register_file_association() -> Result<crate::win_assoc::FileAssocStatus, String> {
    crate::win_assoc::register()
}

#[tauri::command]
pub fn unregister_file_association() -> Result<crate::win_assoc::FileAssocStatus, String> {
    crate::win_assoc::unregister()
}

// ───────────────────────────── window modes (compact / full) ─────────────────────────────

/// True when this first-launch invocation was triggered by opening an APK file
/// (command line, "Open with", file association), so the frontend should start
/// in the compact mini-installer layout.
#[tauri::command]
pub fn get_launch_mode() -> bool {
    std::env::args().skip(1).any(|a| {
        !a.starts_with('-') && apk_core::supported_extension(&a) && std::path::Path::new(&a).is_file()
    })
}

/// Switches the main window between the compact mini-installer (480×600) and
/// the full application window (1120×740).
#[tauri::command]
pub fn set_window_mode(app: AppHandle, compact: bool) -> Result<(), String> {
    crate::apply_window_mode(&app, compact)?;
    crate::logger::info(&format!("window mode -> {}", if compact { "compact" } else { "full" }));
    Ok(())
}

/// Auto-fit the compact window height to its measured content (no blank area).
#[tauri::command]
pub fn set_compact_height(app: AppHandle, height: f64) -> Result<(), String> {
    crate::set_compact_height(&app, height)
}

/// Called by the frontend once the first layout is ready; the main window is
/// created hidden so it never flashes at the wrong size / empty white frame.
#[tauri::command]
pub fn ui_ready(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.set_focus();
        crate::logger::info("main window shown (ui_ready)");
    }
}
