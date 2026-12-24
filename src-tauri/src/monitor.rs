//! Background device monitor: auto-detects connected ADB devices, keeps
//! saved wireless records in sync with live ADB state, retries reconnects
//! with backoff, refreshes mDNS services and LAN hints, and pushes snapshots
//! to the UI.

use crate::adb::{self, DeviceInfo};
use crate::config::{now_ms, SavedDevice};
use crate::state::{
    build_snapshot, mdns_for_serial, record_matches_any, ActionResult, AppState, Inner, Snapshot,
};
use crate::suggest;
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

static ID_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn new_record_id() -> String {
    let n = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("dev-{:x}-{:x}", now_ms(), n)
}

pub fn emit_snapshot_sync(app: &AppHandle, state: &Arc<AppState>) -> Snapshot {
    let snap = {
        let inner = state.inner.lock().unwrap();
        build_snapshot(&inner)
    };
    let json = serde_json::to_string(&snap).unwrap_or_default();
    let changed = {
        let mut inner = state.inner.lock().unwrap();
        if inner.last_snapshot_json == json {
            false
        } else {
            inner.last_snapshot_json = json;
            true
        }
    };
    if changed {
        let _ = app.emit("state-changed", &snap);
    }
    snap
}

pub fn snapshot_now(state: &Arc<AppState>) -> Snapshot {
    let inner = state.inner.lock().unwrap();
    build_snapshot(&inner)
}

/// Resolves adb, reads its version and starts the ADB server.
pub async fn init_adb(state: &Arc<AppState>) {
    let configured = {
        let inner = state.inner.lock().unwrap();
        inner.config.adb_path.clone()
    };
    let found = adb::find_adb(configured.as_deref());
    let Some(path) = found else {
        let mut inner = state.inner.lock().unwrap();
        inner.adb_path = None;
        inner.adb_version = None;
        inner.server_ok = false;
        inner.adb_error = Some(
            "未找到 adb.exe。请安装 Android platform-tools，或在“设置”中指定 adb.exe 路径。"
                .to_string(),
        );
        crate::logger::warn("adb not found");
        return;
    };
    let ver = adb::version(&path).await;
    if ver.is_none() {
        let mut inner = state.inner.lock().unwrap();
        inner.adb_path = Some(path.clone());
        inner.adb_version = None;
        inner.server_ok = false;
        inner.adb_error = Some(format!("无法执行 adb：{}", path.display()));
        return;
    }
    let started = adb::start_server(&path).await;
    {
        let mut inner = state.inner.lock().unwrap();
        inner.adb_path = Some(path.clone());
        inner.adb_version = ver;
        inner.server_ok = started.ok;
        inner.adb_error = if started.ok {
            None
        } else {
            Some(format!("ADB server 启动失败：{}", started.combined()))
        };
        inner.last_server_retry = Some(Instant::now());
    }
    crate::logger::info(&format!("adb ready: {}", path.display()));
}

pub fn spawn(app: AppHandle, state: Arc<AppState>) {
    tauri::async_runtime::spawn(async move {
        init_adb(&state).await;
        emit_snapshot_sync(&app, &state);
        loop {
            tick(&app, &state).await;
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(1800)) => {}
                _ = state.wake.notified() => {}
            }
        }
    });
}

fn apply_devices_to_state(inner: &mut Inner, devices: Vec<DeviceInfo>, now: i64) -> bool {
    inner.devices = devices;
    let details_map = inner.details.clone();
    let mdns_snapshot = inner.mdns.clone();
    let mut changed = false;
    for rec in inner.config.devices.iter_mut() {
        let matched = inner
            .devices
            .iter()
            .find(|d| record_matches_any(rec, d, &mdns_snapshot))
            .cloned();
        if let Some(dev) = matched {
            if rec.serial.as_deref() != Some(dev.serial.as_str()) {
                rec.serial = Some(dev.serial.clone());
                changed = true;
            }
            if dev.online {
                if rec.status != "online" {
                    rec.status = "online".into();
                    rec.last_connected_at = Some(now);
                    changed = true;
                }
                if rec.message.is_some() {
                    rec.message = None;
                    changed = true;
                }
                if rec.last_error.is_some() {
                    rec.last_error = None;
                    changed = true;
                }
                if rec.last_seen_at.map(|t| now - t > 8000).unwrap_or(true) {
                    rec.last_seen_at = Some(now);
                    changed = true;
                }
                let det = details_map.get(&dev.serial);
                let model = det.and_then(|d| d.model.clone()).or_else(|| dev.model.clone());
                if let Some(m) = model {
                    if rec.model.as_deref() != Some(m.as_str()) {
                        rec.model = Some(m);
                        changed = true;
                    }
                }
                if let Some(av) = det.and_then(|d| d.android_version.clone()) {
                    if rec.android_version.as_deref() != Some(av.as_str()) {
                        rec.android_version = Some(av);
                        changed = true;
                    }
                }
            } else {
                let new_status = if dev.state == "unauthorized" {
                    "unauthorized"
                } else {
                    "offline"
                };
                if rec.status != new_status {
                    rec.status = new_status.into();
                    changed = true;
                }
                let msg = if dev.state == "unauthorized" {
                    "设备未授权：请在手机上允许调试".to_string()
                } else {
                    format!("ADB 状态：{}", dev.state)
                };
                if rec.message.as_deref() != Some(msg.as_str()) {
                    rec.message = Some(msg);
                    changed = true;
                }
            }
        } else if rec.status == "online" {
            rec.status = "offline".into();
            rec.message = Some("设备已断开".into());
            changed = true;
        }
    }
    changed
}

fn update_auto_backoff(inner: &mut Inner, id: &str) {
    inner.last_auto_attempt.insert(id.to_string(), Instant::now());
}

pub async fn tick(app: &AppHandle, state: &Arc<AppState>) {
    // Resolve adb each tick if it is missing (user may install platform-tools later).
    let adb = {
        let mut inner = state.inner.lock().unwrap();
        if inner.adb_path.is_none() {
            let configured = inner.config.adb_path.clone();
            if let Some(p) = adb::find_adb(configured.as_deref()) {
                inner.adb_path = Some(p);
            }
        }
        inner.adb_path.clone()
    };
    let Some(adb) = adb else {
        let mut inner = state.inner.lock().unwrap();
        inner.adb_error = Some(
            "未找到 adb.exe。请安装 Android platform-tools，或在“设置”中指定 adb.exe 路径。"
                .to_string(),
        );
        drop(inner);
        emit_snapshot_sync(app, state);
        return;
    };

    // ADB version / server bring-up if needed.
    let need_init = {
        let inner = state.inner.lock().unwrap();
        inner.adb_version.is_none() || !inner.server_ok
    };
    if need_init {
        let ver = adb::version(&adb).await;
        let started = adb::start_server(&adb).await;
        let mut inner = state.inner.lock().unwrap();
        if let Some(v) = ver {
            inner.adb_version = Some(v);
        }
        inner.server_ok = started.ok;
        if started.ok {
            inner.adb_error = None;
        } else {
            inner.adb_error = Some(format!("ADB server 启动失败：{}", started.combined()));
        }
    }

    // 1. Devices.
    let out = adb::list_devices(&adb).await;
    let mut server_ok = out.ok && !out.timed_out && out.spawn_error.is_none();
    let mut adb_error = if server_ok {
        None
    } else {
        Some(format!("ADB 设备查询失败：{}", out.combined()))
    };
    let mut devices = if out.timed_out {
        Vec::new()
    } else {
        adb::parse_devices(&out.stdout)
    };

    // If the device query failed, try to start the server again, rate-limited.
    if !server_ok {
        let retry = {
            let inner = state.inner.lock().unwrap();
            inner
                .last_server_retry
                .map(|t| t.elapsed() > Duration::from_secs(6))
                .unwrap_or(true)
        };
        if retry {
            let started = adb::start_server(&adb).await;
            if started.ok {
                server_ok = true;
                adb_error = None;
                if let Ok(out2) = tokio::time::timeout(Duration::from_secs(4), async {
                    adb::list_devices(&adb).await
                })
                .await
                {
                    if out2.ok {
                        devices = adb::parse_devices(&out2.stdout);
                    }
                }
            }
            let mut inner = state.inner.lock().unwrap();
            inner.last_server_retry = Some(Instant::now());
        }
    }

    {
        let mut inner = state.inner.lock().unwrap();
        inner.server_ok = server_ok;
        inner.adb_error = adb_error.clone();
    }

    // 2. Device details (model / Android version / SDK), cached and refreshed lazily.
    let serials_to_query: Vec<String> = {
        let inner = state.inner.lock().unwrap();
        devices
            .iter()
            .filter(|d| d.online)
            .filter(|d| {
                inner
                    .details_at
                    .get(&d.serial)
                    .map(|t| t.elapsed() > Duration::from_secs(45))
                    .unwrap_or(true)
            })
            .take(6)
            .map(|d| d.serial.clone())
            .collect()
    };
    if !serials_to_query.is_empty() {
        let mut fetched = Vec::new();
        for serial in &serials_to_query {
            let det = adb::device_details(&adb, serial).await;
            fetched.push((serial.clone(), det));
        }
        let mut inner = state.inner.lock().unwrap();
        for (serial, det) in fetched {
            inner.details_at.insert(serial.clone(), Instant::now());
            if det.model.is_some() || det.sdk.is_some() {
                inner.details.insert(serial, det);
            }
        }
    }

    // 3. mDNS services (every ~8 s).
    let need_mdns = {
        let inner = state.inner.lock().unwrap();
        inner
            .mdns_at
            .map(|t| t.elapsed() > Duration::from_secs(8))
            .unwrap_or(true)
    };
    let mut fresh_mdns: Option<Vec<adb::MdnsService>> = None;
    if need_mdns && server_ok {
        fresh_mdns = Some(adb::mdns_services(&adb).await);
    }

    // 4. LAN hints (interfaces + ARP), every ~25 s.
    let need_lan = {
        let inner = state.inner.lock().unwrap();
        inner
            .lan_at
            .map(|t| t.elapsed() > Duration::from_secs(25))
            .unwrap_or(true)
    };
    let mut fresh_lan: Option<suggest::LanCache> = None;
    if need_lan {
        fresh_lan = tokio::task::spawn_blocking(suggest::collect_lan).await.ok();
    }

    // 5. Apply to state and persist changed records.
    let now = now_ms();
    {
        let mut inner = state.inner.lock().unwrap();
        if let Some(m) = fresh_mdns {
            inner.mdns = m;
            inner.mdns_at = Some(Instant::now());
        }
        if let Some(l) = fresh_lan {
            inner.lan = l;
            inner.lan_at = Some(Instant::now());
        }
        let changed = apply_devices_to_state(&mut inner, devices.clone(), now);
        if changed {
            let _ = inner.config.save();
        }
    }

    // 6. Auto-reconnect saved wireless devices (with exponential backoff).
    let candidates: Vec<String> = {
        let inner = state.inner.lock().unwrap();
        if !inner.config.auto_reconnect {
            Vec::new()
        } else {
            inner
                .config
                .devices
                .iter()
                .filter(|r| r.auto_connect && !r.paused)
                .filter(|r| !inner.connecting.contains(&r.id))
                .filter(|r| {
                    !inner
                        .devices
                        .iter()
                        .any(|d| d.online && record_matches_any(r, d, &inner.mdns))
                })
                .filter(|r| {
                    let fails = inner.auto_failures.get(&r.id).copied().unwrap_or(0).min(4);
                    let delay_ms = (6000u64.saturating_mul(1u64 << fails.min(3))).min(45000);
                    inner
                        .last_auto_attempt
                        .get(&r.id)
                        .map(|t| t.elapsed() >= Duration::from_millis(delay_ms))
                        .unwrap_or(true)
                })
                .take(2)
                .map(|r| r.id.clone())
                .collect()
        }
    };
    let mut attempted = false;
    for id in candidates {
        attempted = true;
        let _ = connect_record(app, state, &id, false).await;
    }

    if attempted {
        // Pick up devices that just appeared.
        if let Ok(out) = tokio::time::timeout(Duration::from_secs(4), adb::list_devices(&adb)).await {
            if out.ok {
                let devs = adb::parse_devices(&out.stdout);
                let mut inner = state.inner.lock().unwrap();
                let changed = apply_devices_to_state(&mut inner, devs, now_ms());
                if changed {
                    let _ = inner.config.save();
                }
            }
        }
    }

    // 7. Push snapshot if anything changed.
    let _ = emit_snapshot_sync(app, state);
}

fn is_serial_bound_to_other(inner: &Inner, serial: &str, record_id: &str) -> bool {
    inner.config.devices.iter().any(|r| {
        r.id != record_id
            && (r.serial.as_deref() == Some(serial)
                || r.mdns_name
                    .as_ref()
                    .map(|m| serial == m || serial.starts_with(&format!("{m}.")))
                    .unwrap_or(false))
    })
}

/// Connects (or reconnects) a saved wireless record.
/// `manual == true`: user-initiated, ignores backoff and unpauses the record.
pub async fn connect_record(
    app: &AppHandle,
    state: &Arc<AppState>,
    id: &str,
    manual: bool,
) -> ActionResult {
    let (adb, addr, before) = {
        let mut inner = state.inner.lock().unwrap();
        if inner.connecting.contains(id) {
            return ActionResult::err("该设备正在连接中，请稍候…");
        }
        let Some(adb) = inner.adb_path.clone() else {
            return ActionResult::err(
                "未找到 adb.exe。请先在“设置”中指定 adb.exe 路径，或安装 Android platform-tools。",
            );
        };
        let Some(rec) = inner.config.devices.iter_mut().find(|r| r.id == id) else {
            return ActionResult::err("设备记录不存在（可能已被删除）");
        };
        let addr = rec.address();
        if manual {
            rec.paused = false;
        }
        rec.message = Some("正在连接…".into());
        inner.connecting.insert(id.to_string());
        inner
            .connecting_message
            .insert(id.to_string(), format!("正在连接 {addr}…"));
        let before: HashSet<String> = inner.devices.iter().map(|d| d.serial.clone()).collect();
        inner
            .before_connect_serials
            .insert(id.to_string(), before.clone());
        let _ = inner.config.save();
        (adb, addr, before)
    };
    emit_snapshot_sync(app, state);

    let target_host = addr_host(&addr);
    let target_port = addr_port(&addr);
    let (ok, msg) = adb::connect(&adb, &target_host, target_port).await;
    crate::logger::info(&format!("adb connect {addr}: ok={ok} msg={msg}"));

    if ok {
        // Refresh mDNS so an already-connected device that adb exposes under
        // an "adb-…._adb-tls-connect._tcp" serial can be mapped back to host:port.
        let fresh_mdns = adb::mdns_services(&adb).await;
        {
            let mut inner = state.inner.lock().unwrap();
            if !fresh_mdns.is_empty() {
                inner.mdns = fresh_mdns;
                inner.mdns_at = Some(Instant::now());
            }
        }
        let mut found: Option<DeviceInfo> = None;
        let mut last_devs: Vec<DeviceInfo> = Vec::new();
        for _ in 0..6 {
            tokio::time::sleep(Duration::from_millis(380)).await;
            let out = adb::list_devices(&adb).await;
            if !out.ok {
                continue;
            }
            let devs = adb::parse_devices(&out.stdout);
            let hit = devs
                .iter()
                .find(|d| d.serial == addr)
                .cloned()
                .or_else(|| {
                    let inner = state.inner.lock().unwrap();
                    let rec = inner.config.devices.iter().find(|r| r.id == id);
                    rec.and_then(|r| {
                        devs.iter()
                            .find(|d| record_matches_any(r, d, &inner.mdns))
                            .cloned()
                    })
                })
                .or_else(|| {
                    // mDNS auto-connect produces an "adb-…" serial; map it to
                    // host:port through the freshly read mDNS services.
                    let inner = state.inner.lock().unwrap();
                    devs.iter()
                        .find(|d| {
                            mdns_for_serial(&inner.mdns, &d.serial)
                                .map(|m| m.host == target_host && m.port == target_port)
                                .unwrap_or(false)
                        })
                        .cloned()
                })
                .or_else(|| {
                    // Last resort: a brand new wireless device that appeared
                    // during this connect attempt.
                    let inner = state.inner.lock().unwrap();
                    devs.iter()
                        .find(|d| {
                            d.wireless
                                && !before.contains(&d.serial)
                                && !is_serial_bound_to_other(&inner, &d.serial, id)
                        })
                        .cloned()
                });
            last_devs = devs;
            if let Some(d) = hit {
                found = Some(d);
                break;
            }
        }

        match found {
            Some(dev) if dev.online => {
                let now = now_ms();
                let mdns_name = {
                    let inner = state.inner.lock().unwrap();
                    mdns_for_serial(&inner.mdns, &dev.serial).map(|m| m.name.clone())
                };
                let mut inner = state.inner.lock().unwrap();
                inner.devices = last_devs;
                inner.connecting.remove(id);
                inner.connecting_message.remove(id);
                inner.auto_failures.remove(id);
                update_auto_backoff(&mut inner, id);
                let serial = dev.serial.clone();
                if let Some(rec) = inner.config.devices.iter_mut().find(|r| r.id == id) {
                    rec.serial = Some(dev.serial.clone());
                    if rec.mdns_name.is_none() {
                        rec.mdns_name = mdns_name;
                    }
                    if rec.model.is_none() {
                        rec.model = dev.model.clone();
                    }
                    rec.status = "online".into();
                    rec.message = None;
                    rec.last_error = None;
                    rec.last_connected_at = Some(now);
                    rec.last_seen_at = Some(now);
                    rec.paused = false;
                }
                let _ = inner.config.save();
                drop(inner);
                let _ = emit_snapshot_sync(app, state);
                ActionResult {
                    ok: true,
                    message: format!("已连接 {addr}"),
                    record_id: Some(id.to_string()),
                    serial: Some(serial),
                }
            }
            Some(dev) => {
                // adb knows the target, but it is offline / unauthorized.
                let message = if dev.state == "unauthorized" {
                    "设备未授权：请在手机上允许调试".to_string()
                } else {
                    format!("已与设备建立 ADB 通道，但设备状态为 {}。请查看手机屏幕并重试。", dev.state)
                };
                let mut inner = state.inner.lock().unwrap();
                inner.devices = last_devs;
                inner.connecting.remove(id);
                inner.connecting_message.remove(id);
                inner.auto_failures.entry(id.to_string()).and_modify(|v| *v = (*v + 1).min(4)).or_insert(1);
                update_auto_backoff(&mut inner, id);
                if let Some(rec) = inner.config.devices.iter_mut().find(|r| r.id == id) {
                    rec.serial = Some(dev.serial.clone());
                    rec.status = "failed".into();
                    rec.last_error = Some(message.clone());
                    rec.message = Some(message.clone());
                }
                let _ = inner.config.save();
                drop(inner);
                let _ = emit_snapshot_sync(app, state);
                ActionResult::err(message)
            }
            None => {
                let message = "adb 报告连接成功，但设备未出现在设备列表中。请稍后重试，或检查手机是否仍开启无线调试。".to_string();
                let mut inner = state.inner.lock().unwrap();
                inner.connecting.remove(id);
                inner.connecting_message.remove(id);
                inner.auto_failures.entry(id.to_string()).and_modify(|v| *v = (*v + 1).min(4)).or_insert(1);
                update_auto_backoff(&mut inner, id);
                if let Some(rec) = inner.config.devices.iter_mut().find(|r| r.id == id) {
                    rec.status = "failed".into();
                    rec.last_error = Some(message.clone());
                    rec.message = Some(message.clone());
                }
                let _ = inner.config.save();
                drop(inner);
                let _ = emit_snapshot_sync(app, state);
                ActionResult::err(message)
            }
        }
    } else {
        let mut inner = state.inner.lock().unwrap();
        inner.connecting.remove(id);
        inner.connecting_message.remove(id);
        inner
            .auto_failures
            .entry(id.to_string())
            .and_modify(|v| *v = (*v + 1).min(4))
            .or_insert(1);
        update_auto_backoff(&mut inner, id);
        if let Some(rec) = inner.config.devices.iter_mut().find(|r| r.id == id) {
            rec.status = "failed".into();
            rec.last_error = Some(msg.clone());
            rec.message = Some(msg.clone());
        }
        let _ = inner.config.save();
        drop(inner);
        let _ = emit_snapshot_sync(app, state);
        ActionResult::err(msg)
    }
}

fn addr_host(addr: &str) -> String {
    addr.rsplit_once(':').map(|(h, _)| h.to_string()).unwrap_or_else(|| addr.to_string())
}
fn addr_port(addr: &str) -> u16 {
    addr.rsplit_once(':').and_then(|(_, p)| p.parse().ok()).unwrap_or(5555)
}

/// Inserts or updates a saved record by host:port. Does not connect.
pub fn upsert_record_locked(
    inner: &mut Inner,
    host: &str,
    port: u16,
    name: Option<String>,
    mdns_name: Option<String>,
) -> Result<String, String> {
    if let Some(rec) = inner
        .config
        .devices
        .iter_mut()
        .find(|r| r.host == host && r.port == port)
    {
        if let Some(n) = name {
            let n = n.trim().to_string();
            rec.name = if n.is_empty() { None } else { Some(n) };
        }
        if mdns_name.is_some() {
            rec.mdns_name = mdns_name;
        }
        return Ok(rec.id.clone());
    }
    let id = new_record_id();
    let cleaned_name = name.and_then(|n| {
        let t = n.trim().to_string();
        if t.is_empty() {
            None
        } else {
            Some(t)
        }
    });
    inner.config.devices.push(SavedDevice {
        id: id.clone(),
        host: host.to_string(),
        port,
        name: cleaned_name,
        auto_connect: true,
        paused: false,
        serial: None,
        mdns_name,
        model: None,
        android_version: None,
        status: "unknown".into(),
        message: Some("尚未连接".into()),
        last_error: None,
        created_at: now_ms(),
        last_connected_at: None,
        last_seen_at: None,
    });
    Ok(id)
}
