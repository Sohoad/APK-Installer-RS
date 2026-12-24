use crate::adb::{DeviceDetails, DeviceInfo, MdnsService};
use crate::config::{now_ms, AppConfig};
use crate::suggest::LanCache;
use apk_core::ApkInfo;
use serde::Serialize;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionResult {
    pub ok: bool,
    pub message: String,
    pub record_id: Option<String>,
    pub serial: Option<String>,
}

impl ActionResult {
    pub fn ok(message: impl Into<String>) -> Self {
        Self {
            ok: true,
            message: message.into(),
            record_id: None,
            serial: None,
        }
    }
    pub fn err(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            message: message.into(),
            record_id: None,
            serial: None,
        }
    }
}

pub struct Inner {
    pub config: AppConfig,
    pub adb_path: Option<PathBuf>,
    pub adb_version: Option<String>,
    pub adb_error: Option<String>,
    pub server_ok: bool,
    pub devices: Vec<DeviceInfo>,
    pub details: HashMap<String, DeviceDetails>,
    pub details_at: HashMap<String, Instant>,
    pub mdns: Vec<MdnsService>,
    pub mdns_at: Option<Instant>,
    pub lan: LanCache,
    pub lan_at: Option<Instant>,
    /// Records with an in-flight `adb connect`.
    pub connecting: HashSet<String>,
    /// Transient message while connecting.
    pub connecting_message: HashMap<String, String>,
    pub last_auto_attempt: HashMap<String, Instant>,
    pub auto_failures: HashMap<String, u32>,
    /// Wireless devices seen right before an in-flight connect (used to bind
    /// an mDNS-style serial to the record that caused it to appear).
    pub before_connect_serials: HashMap<String, HashSet<String>>,
    pub current_apk: Option<ApkInfo>,
    pub installing: bool,
    pub install_logs: VecDeque<String>,
    pub last_snapshot_json: String,
    pub last_server_retry: Option<Instant>,
    pub shutting_down: bool,
}

pub struct AppState {
    pub inner: Mutex<Inner>,
    pub wake: Notify,
    pub install_cancel: Mutex<Option<CancellationToken>>,
}

impl AppState {
    pub fn new(config: AppConfig) -> Self {
        Self {
            inner: Mutex::new(Inner {
                config,
                adb_path: None,
                adb_version: None,
                adb_error: None,
                server_ok: false,
                devices: Vec::new(),
                details: HashMap::new(),
                details_at: HashMap::new(),
                mdns: Vec::new(),
                mdns_at: None,
                lan: LanCache::default(),
                lan_at: None,
                connecting: HashSet::new(),
                connecting_message: HashMap::new(),
                last_auto_attempt: HashMap::new(),
                auto_failures: HashMap::new(),
                before_connect_serials: HashMap::new(),
                current_apk: None,
                installing: false,
                install_logs: VecDeque::new(),
                last_snapshot_json: String::new(),
                last_server_retry: None,
                shutting_down: false,
            }),
            wake: Notify::new(),
            install_cancel: Mutex::new(None),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdbStatus {
    pub available: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    pub server_ok: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceView {
    pub serial: String,
    pub state: String,
    pub online: bool,
    pub wireless: bool,
    pub model: Option<String>,
    pub manufacturer: Option<String>,
    pub android_version: Option<String>,
    pub sdk: Option<u32>,
    pub product: Option<String>,
    pub transport_id: Option<String>,
    pub host: Option<String>,
    pub port: Option<u16>,
    pub saved: bool,
    pub record_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordView {
    pub id: String,
    pub host: String,
    pub port: u16,
    pub address: String,
    pub name: Option<String>,
    pub auto_connect: bool,
    pub paused: bool,
    pub status: String,
    pub message: Option<String>,
    pub last_error: Option<String>,
    pub serial: Option<String>,
    pub matched_serial: Option<String>,
    pub model: Option<String>,
    pub android_version: Option<String>,
    pub last_connected_at: Option<i64>,
    pub last_seen_at: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub adb: AdbStatus,
    pub devices: Vec<DeviceView>,
    pub records: Vec<RecordView>,
    pub mdns: Vec<MdnsService>,
    pub installing: bool,
    pub now: i64,
}

/// Finds the mDNS connect service matching an adb serial such as
/// `adb-87fbd165-UfRctd._adb-tls-connect._tcp`.
pub fn mdns_for_serial<'a>(mdns: &'a [MdnsService], serial: &str) -> Option<&'a MdnsService> {
    mdns.iter().find(|m| {
        m.kind == "connect"
            && (serial == m.name
                || serial.starts_with(&format!("{}.", m.name))
                || serial.contains(&m.name))
    })
}

pub fn record_matches_device(rec: &crate::config::SavedDevice, dev: &DeviceInfo) -> bool {
    if let Some(s) = &rec.serial {
        if s == &dev.serial {
            return true;
        }
    }
    if dev.serial == rec.address() {
        return true;
    }
    if let Some(m) = &rec.mdns_name {
        if dev.serial == *m || dev.serial.starts_with(&format!("{m}.")) {
            return true;
        }
    }
    false
}

/// Like [`record_matches_device`] but also maps an mDNS-style ADB serial
/// (`adb-xxxx._adb-tls-connect._tcp`) to a record through the mDNS service's
/// host/port. The same phone can appear twice in `adb devices` (once for the
/// mDNS transport, once for an explicit ip:port connection); both belong to
/// the same saved record.
pub fn record_matches_any(
    rec: &crate::config::SavedDevice,
    dev: &DeviceInfo,
    mdns: &[MdnsService],
) -> bool {
    if record_matches_device(rec, dev) {
        return true;
    }
    mdns_for_serial(mdns, &dev.serial)
        .map(|m| m.host == rec.host && m.port == rec.port)
        .unwrap_or(false)
}

pub fn build_devices(inner: &Inner) -> Vec<DeviceView> {
    inner
        .devices
        .iter()
        .map(|d| {
            let details = inner.details.get(&d.serial);
            let mdns_hit = if d.wireless && d.host.is_none() {
                mdns_for_serial(&inner.mdns, &d.serial)
            } else {
                None
            };
            let host = d.host.clone().or_else(|| mdns_hit.map(|m| m.host.clone()));
            let port = d.port.or_else(|| mdns_hit.map(|m| m.port));
            let matched = inner
                .config
                .devices
                .iter()
                .find(|r| record_matches_any(r, d, &inner.mdns));
            DeviceView {
                serial: d.serial.clone(),
                state: d.state.clone(),
                online: d.online,
                wireless: d.wireless,
                model: details
                    .and_then(|x| x.model.clone())
                    .or_else(|| d.model.clone()),
                manufacturer: details.and_then(|x| x.manufacturer.clone()),
                android_version: details.and_then(|x| x.android_version.clone()),
                sdk: details.and_then(|x| x.sdk),
                product: d.product.clone(),
                transport_id: d.transport_id.clone(),
                host,
                port,
                saved: matched.is_some(),
                record_id: matched.map(|r| r.id.clone()),
            }
        })
        .collect()
}

pub fn build_records(inner: &Inner) -> Vec<RecordView> {
    inner
        .config
        .devices
        .iter()
        .map(|rec| {
            let matched = inner
                .devices
                .iter()
                .find(|d| record_matches_any(rec, d, &inner.mdns));
            let connecting = inner.connecting.contains(&rec.id);
            let (status, message, model, android_version) = if let Some(dev) = matched {
                let details = inner.details.get(&dev.serial);
                let model = details.and_then(|x| x.model.clone()).or_else(|| dev.model.clone());
                let av = details.and_then(|x| x.android_version.clone());
                if dev.online {
                    ("online".to_string(), None, model, av)
                } else if dev.state == "unauthorized" {
                    (
                        "unauthorized".to_string(),
                        Some("设备未授权：请在手机上允许调试".to_string()),
                        model,
                        av,
                    )
                } else {
                    (
                        "offline".to_string(),
                        Some(format!("ADB 状态：{}", dev.state)),
                        model,
                        av,
                    )
                }
            } else if connecting {
                (
                    "connecting".to_string(),
                    inner
                        .connecting_message
                        .get(&rec.id)
                        .cloned()
                        .or_else(|| Some("正在连接…".into())),
                    rec.model.clone(),
                    rec.android_version.clone(),
                )
            } else if rec.paused {
                (
                    "paused".to_string(),
                    Some("已手动断开，自动重连已暂停".to_string()),
                    rec.model.clone(),
                    rec.android_version.clone(),
                )
            } else if rec.status == "failed" {
                (
                    "failed".to_string(),
                    rec.last_error.clone().or_else(|| Some("连接失败".into())),
                    rec.model.clone(),
                    rec.android_version.clone(),
                )
            } else if rec.status == "unknown" {
                ("unknown".to_string(), Some("尚未连接".to_string()), rec.model.clone(), rec.android_version.clone())
            } else {
                (
                    "offline".to_string(),
                    rec.message
                        .clone()
                        .or_else(|| rec.last_error.clone())
                        .or_else(|| Some("未连接".into())),
                    rec.model.clone(),
                    rec.android_version.clone(),
                )
            };
            RecordView {
                id: rec.id.clone(),
                host: rec.host.clone(),
                port: rec.port,
                address: rec.address(),
                name: rec.name.clone(),
                auto_connect: rec.auto_connect,
                paused: rec.paused,
                status,
                message,
                last_error: rec.last_error.clone(),
                serial: rec.serial.clone(),
                matched_serial: matched.map(|d| d.serial.clone()),
                model,
                android_version,
                last_connected_at: rec.last_connected_at,
                last_seen_at: rec.last_seen_at,
                created_at: rec.created_at,
            }
        })
        .collect()
}

pub fn build_snapshot(inner: &Inner) -> Snapshot {
    Snapshot {
        adb: AdbStatus {
            available: inner.adb_path.is_some(),
            path: inner.adb_path.as_ref().map(|p| p.to_string_lossy().to_string()),
            version: inner.adb_version.clone(),
            server_ok: inner.server_ok,
            error: inner.adb_error.clone(),
        },
        devices: build_devices(inner),
        records: build_records(inner),
        mdns: inner.mdns.clone(),
        installing: inner.installing,
        now: now_ms(),
    }
}
