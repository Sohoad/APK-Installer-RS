use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// A wireless debugging target remembered by the app.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SavedDevice {
    pub id: String,
    pub host: String,
    pub port: u16,
    /// Optional user label. When absent the UI falls back to model / host.
    pub name: Option<String>,
    pub auto_connect: bool,
    /// Set when the user explicitly disconnects; suppresses auto reconnect
    /// until the user connects again.
    pub paused: bool,
    /// The ADB serial the record was last matched to (usually "host:port",
    /// but mDNS auto-connect may produce an "adb-…_adb-tls-connect._tcp" serial).
    pub serial: Option<String>,
    /// mDNS instance name discovered for this target, if any.
    pub mdns_name: Option<String>,
    pub model: Option<String>,
    pub android_version: Option<String>,
    pub status: String,
    pub message: Option<String>,
    pub last_error: Option<String>,
    pub created_at: i64,
    pub last_connected_at: Option<i64>,
    pub last_seen_at: Option<i64>,
}

impl Default for SavedDevice {
    fn default() -> Self {
        Self {
            id: String::new(),
            host: String::new(),
            port: 0,
            name: None,
            auto_connect: true,
            paused: false,
            serial: None,
            mdns_name: None,
            model: None,
            android_version: None,
            status: "unknown".into(),
            message: None,
            last_error: None,
            created_at: now_ms(),
            last_connected_at: None,
            last_seen_at: None,
        }
    }
}

impl SavedDevice {
    pub fn address(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    /// Explicit adb.exe path. Empty/None means auto-detect.
    pub adb_path: Option<String>,
    /// "system" | "light" | "dark"
    pub theme: String,
    /// Automatically reconnect saved wireless devices in the background.
    pub auto_reconnect: bool,
    /// Launch the app on the device after a successful install / update.
    pub auto_open_app: bool,
    /// Quit this installer after auto-launching the app.
    pub close_after_launch: bool,
    /// Last selected device serial, restored when it is still connected.
    pub last_device: Option<String>,
    /// Remembered wireless debugging devices.
    pub devices: Vec<SavedDevice>,
    /// Last opened package, offered as a quick re-open on next start.
    pub last_apk_path: Option<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            adb_path: None,
            theme: "system".into(),
            auto_reconnect: true,
            auto_open_app: true,
            close_after_launch: true,
            last_device: None,
            devices: Vec::new(),
            last_apk_path: None,
        }
    }
}

pub fn data_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ApkInstallerRs")
}

pub fn local_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ApkInstallerRs")
}

pub fn config_path() -> PathBuf {
    data_dir().join("config.json")
}

pub fn log_dir() -> PathBuf {
    local_dir().join("logs")
}

impl AppConfig {
    pub fn load() -> Self {
        let path = config_path();
        match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<AppConfig>(&text) {
                Ok(cfg) => cfg,
                Err(_) => {
                    // Keep a copy of an unreadable config instead of silently overwriting it.
                    let backup = path.with_extension(format!("corrupt-{}.json", now_ms()));
                    let _ = std::fs::copy(&path, backup);
                    AppConfig::default()
                }
            },
            Err(_) => AppConfig::default(),
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let dir = data_dir();
        std::fs::create_dir_all(&dir).map_err(|e| format!("创建配置目录失败: {e}"))?;
        let path = config_path();
        let tmp = dir.join(format!("config.{}.tmp", std::process::id()));
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, json).map_err(|e| format!("写入配置失败: {e}"))?;
        std::fs::rename(&tmp, &path).map_err(|e| format!("保存配置失败: {e}"))?;
        Ok(())
    }
}
