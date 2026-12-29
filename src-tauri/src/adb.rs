//! Thin async wrapper around the Android platform-tools `adb.exe`.
//!
//! The original APK-Installer delegates to ADB as well; for the first Rust
//! version we intentionally call the same tool (auto-detected from the Android
//! SDK / PATH) instead of re-implementing the ADB transport and TLS pairing.

use serde::Serialize;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub serial: String,
    pub state: String,
    pub online: bool,
    pub model: Option<String>,
    pub product: Option<String>,
    pub device: Option<String>,
    pub transport_id: Option<String>,
    pub wireless: bool,
    pub host: Option<String>,
    pub port: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MdnsService {
    pub name: String,
    /// "connect" or "pair"
    pub kind: String,
    pub service: String,
    pub host: String,
    pub port: u16,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DeviceDetails {
    pub model: Option<String>,
    pub manufacturer: Option<String>,
    pub android_version: Option<String>,
    pub sdk: Option<u32>,
    pub hardware: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledPackage {
    pub version_code: u64,
    pub version_name: Option<String>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub struct CmdOutput {
    pub ok: bool,
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub spawn_error: Option<String>,
}

impl CmdOutput {
    pub fn combined(&self) -> String {
        let mut s = self.stdout.trim().to_string();
        let e = self.stderr.trim();
        if !e.is_empty() {
            if !s.is_empty() {
                s.push('\n');
            }
            s.push_str(e);
        }
        s
    }
}

/// Locate adb.exe. Order: explicit setting, %ADB%, Android SDK default
/// location, platform-tools downloaded by this app, PATH, legacy SDK paths.
pub fn find_adb(configured: Option<&str>) -> Option<PathBuf> {
    let exe = if cfg!(windows) { "adb.exe" } else { "adb" };
    // An explicitly configured adb always wins (also after the in-app
    // "install ADB environment" flow sets it).
    if let Some(p) = configured {
        let p = p.trim().trim_matches('"');
        if !p.is_empty() && Path::new(p).is_file() {
            return Some(PathBuf::from(p));
        }
    }
    // Dev/test hook: simulate a machine with no system ADB to exercise the
    // missing-environment banner and one-click installer.
    if std::env::var_os("APK_INSTALLER_FORCE_NO_ADB").is_some() {
        return None;
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(p) = std::env::var("ADB") {
        let p = p.trim().trim_matches('"');
        if !p.is_empty() {
            candidates.push(PathBuf::from(p));
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(
            PathBuf::from(&local)
                .join("Android")
                .join("Sdk")
                .join("platform-tools")
                .join(exe),
        );
    }
    candidates.push(app_local_adb());
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            candidates.push(dir.join(exe));
        }
    }
    candidates.push(
        PathBuf::from(r"C:\Program Files (x86)\Android\android-sdk\platform-tools").join(exe),
    );
    candidates.push(PathBuf::from(r"C:\Program Files\Android\android-sdk\platform-tools").join(exe));
    candidates.push(PathBuf::from(r"C:\Android\platform-tools").join(exe));
    candidates.push(PathBuf::from(r"C:\platform-tools").join(exe));
    candidates
        .into_iter()
        .find(|p| p.is_file())
}

pub fn app_local_adb() -> PathBuf {
    crate::config::local_dir().join("platform-tools").join("adb.exe")
}

/// Runs adb with a timeout. The child is killed on timeout or drop.
pub async fn run(adb: &Path, args: &[&str], timeout: Duration) -> CmdOutput {
    let mut cmd = Command::new(adb);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return CmdOutput {
                spawn_error: Some(e.to_string()),
                ..Default::default()
            }
        }
    };
    match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Ok(Ok(out)) => {
            let code = out.status.code();
            CmdOutput {
                ok: out.status.success(),
                code,
                stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
                timed_out: false,
                spawn_error: None,
            }
        }
        Ok(Err(e)) => CmdOutput {
            spawn_error: Some(e.to_string()),
            ..Default::default()
        },
        Err(_) => CmdOutput {
            timed_out: true,
            ..Default::default()
        },
    }
}

pub async fn version(adb: &Path) -> Option<String> {
    let out = run(adb, &["version"], Duration::from_secs(5)).await;
    let text = out.combined();
    for line in text.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("Version ") {
            return Some(rest.split_whitespace().next().unwrap_or(rest).to_string());
        }
    }
    text.lines().next().map(|s| s.trim().to_string())
}

pub async fn start_server(adb: &Path) -> CmdOutput {
    run(adb, &["start-server"], Duration::from_secs(12)).await
}

#[allow(dead_code)]
pub async fn kill_server(adb: &Path) -> CmdOutput {
    run(adb, &["kill-server"], Duration::from_secs(8)).await
}

/// Parses `adb devices -l` output.
pub fn parse_devices(text: &str) -> Vec<DeviceInfo> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty()
            || line.starts_with("List of devices")
            || line.starts_with('*')
            || line.starts_with("adb server")
            || line.starts_with("daemon ")
        {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(serial) = parts.next() else { continue };
        let Some(first_state) = parts.next() else { continue };
        let rest: Vec<&str> = parts.collect();
        let state = if first_state == "no" && rest.first() == Some(&"permissions") {
            "no_permissions".to_string()
        } else {
            first_state.to_string()
        };
        let mut info = DeviceInfo {
            serial: serial.to_string(),
            state,
            ..Default::default()
        };
        let mut wireless = false;
        let mut host: Option<String> = None;
        let mut port: Option<u16> = None;
        if let Some((h, p)) = serial.rsplit_once(':') {
            if h.parse::<Ipv4Addr>().is_ok() {
                if let Ok(pn) = p.parse::<u16>() {
                    wireless = true;
                    host = Some(h.to_string());
                    port = Some(pn);
                }
            }
        }
        if serial.contains("_adb-tls-connect") || serial.contains("._adb-tls-") {
            wireless = true;
        }
        let mut pos = 0usize;
        while pos < rest.len() {
            let tok = rest[pos];
            if tok == "(user" || tok.starts_with("(user") {
                break;
            }
            if let Some((k, v)) = tok.split_once(':') {
                match k {
                    "model" => info.model = Some(v.replace('_', " ")),
                    "product" => info.product = Some(v.to_string()),
                    "device" => info.device = Some(v.to_string()),
                    "transport_id" => info.transport_id = Some(v.to_string()),
                    _ => {}
                }
                pos += 1;
            } else {
                pos += 1;
            }
        }
        info.online = info.state == "device";
        info.wireless = wireless;
        info.host = host;
        info.port = port;
        out.push(info);
    }
    out
}

pub async fn list_devices(adb: &Path) -> CmdOutput {
    run(adb, &["devices", "-l"], Duration::from_secs(4)).await
}

/// Parses `adb mdns services` output.
pub fn parse_mdns(text: &str) -> Vec<MdnsService> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty()
            || line.starts_with("List of")
            || line.starts_with('*')
            || line.starts_with("adb server")
        {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 3 {
            continue;
        }
        let name = tokens[0].to_string();
        let service = tokens
            .iter()
            .find(|t| t.contains("_adb-tls-"))
            .map(|s| s.to_string())
            .unwrap_or_default();
        let kind = if service.contains("_adb-tls-pairing") {
            "pair".to_string()
        } else if service.contains("_adb-tls-connect") {
            "connect".to_string()
        } else {
            continue;
        };
        let addr = tokens
            .iter()
            .rev()
            .find(|t| t.rsplit_once(':').map(|(h, p)| h.parse::<Ipv4Addr>().is_ok() && p.parse::<u16>().is_ok()).unwrap_or(false));
        let Some(addr) = addr else { continue };
        let Some((h, p)) = addr.rsplit_once(':') else { continue };
        let Ok(port) = p.parse::<u16>() else { continue };
        out.push(MdnsService {
            name,
            kind,
            service,
            host: h.to_string(),
            port,
        });
    }
    out
}

pub async fn mdns_services(adb: &Path) -> Vec<MdnsService> {
    let out = run(adb, &["mdns", "services"], Duration::from_secs(4)).await;
    if !out.ok {
        return Vec::new();
    }
    parse_mdns(&out.combined())
}

/// Connects to a wireless debugging endpoint. Returns (ok, message).
pub async fn connect(adb: &Path, host: &str, port: u16) -> (bool, String) {
    let addr = format!("{host}:{port}");
    let out = run(adb, &["connect", &addr], Duration::from_secs(7)).await;
    if out.timed_out {
        return (
            false,
            "连接超时：请确认手机与电脑在同一局域网、IP 与端口正确，且手机已开启“无线调试”。".into(),
        );
    }
    if let Some(err) = &out.spawn_error {
        return (false, format!("无法启动 adb：{err}"));
    }
    let text = out.combined();
    let lower = text.to_ascii_lowercase();
    if lower.contains("connected to") || lower.contains("already connected") {
        return (true, text);
    }
    // adb prints localized OS errors on Windows; keep the raw text and add a
    // hint for the most common failures.
    if lower.contains("refused") || text.contains("积极拒绝") || text.contains("拒绝") {
        return (
            false,
            format!("连接被拒绝：请确认手机已开启无线调试且端口为当前端口。\n{text}"),
        );
    }
    if lower.contains("failed to authenticate") {
        return (
            false,
            "设备拒绝了连接（认证失败）：请重新开启无线调试，或先配对后再连接。".into(),
        );
    }
    if lower.contains("unable to resolve host") || lower.contains("no route to host") || lower.contains("network is unreachable") {
        return (false, format!("网络不可达：请检查 IP 地址与局域网连接。\n{text}"));
    }
    if lower.contains("failed to connect") || lower.contains("cannot connect") || lower.contains("failed") {
        return (false, format!("连接失败：{text}"));
    }
    if text.trim().is_empty() {
        return (false, "adb 没有返回结果（未知错误）".into());
    }
    // adb sometimes exits 0 with a message we did not classify.
    (false, text)
}

pub async fn disconnect(adb: &Path, target: &str) -> (bool, String) {
    let out = run(adb, &["disconnect", target], Duration::from_secs(6)).await;
    if out.timed_out {
        return (false, "断开连接超时".into());
    }
    let text = out.combined();
    let lower = text.to_ascii_lowercase();
    (lower.contains("disconnected") || out.ok, text)
}

/// Pairs with a wireless debugging endpoint using a pairing code.
pub async fn pair(adb: &Path, host: &str, port: u16, code: &str) -> (bool, String) {
    let addr = format!("{host}:{port}");
    let out = run(adb, &["pair", &addr, code.trim()], Duration::from_secs(18)).await;
    if out.timed_out {
        return (
            false,
            "配对超时：请确认使用“使用配对码配对设备”弹窗中的 IP 与配对端口，配对码为 6 位数字。".into(),
        );
    }
    if let Some(err) = &out.spawn_error {
        return (false, format!("无法启动 adb：{err}"));
    }
    let text = out.combined();
    let lower = text.to_ascii_lowercase();
    if lower.contains("successfully paired") {
        return (true, text);
    }
    if lower.contains("wrong password") || lower.contains("failed: wrong") {
        return (false, "配对码错误，请查看手机上最新的配对码后重试。".into());
    }
    if text.trim().is_empty() {
        return (false, "配对失败（adb 没有返回信息）".into());
    }
    (false, format!("配对失败：{text}"))
}

/// Reads model / Android version / SDK / hardware in a single shell call.
pub async fn device_details(adb: &Path, serial: &str) -> DeviceDetails {
    let cmd = "getprop ro.product.model; getprop ro.product.manufacturer; getprop ro.build.version.release; getprop ro.build.version.sdk; getprop ro.boot.hardware";
    let out = run(adb, &["-s", serial, "shell", cmd], Duration::from_secs(5)).await;
    if !out.ok {
        return DeviceDetails::default();
    }
    let lines: Vec<&str> = out
        .stdout
        .lines()
        .map(|l| l.trim_end_matches(['\r', '\n']).trim())
        .collect();
    let get = |i: usize| lines.get(i).filter(|s| !s.is_empty()).map(|s| s.to_string());
    DeviceDetails {
        model: get(0),
        manufacturer: get(1),
        android_version: get(2),
        sdk: get(3).and_then(|s| s.parse::<u32>().ok()),
        hardware: get(4),
    }
}

/// Returns the installed version of a package, if present on the device.
/// `Ok(None)` means the device answered and the package is not installed;
/// `Err` means the state could not be read at all (offline, timeout, unknown
/// output) so callers can show "未能读取安装状态" instead of claiming "未安装".
pub async fn installed_package(
    adb: &Path,
    serial: &str,
    package: &str,
) -> Result<Option<InstalledPackage>, String> {
    // `dumpsys package` works on every Android version; the package argument is
    // limited to safe characters by the caller (it comes from the manifest).
    let out = run(
        adb,
        &["-s", serial, "shell", "dumpsys", "package", package],
        Duration::from_secs(8),
    )
    .await;
    if out.timed_out {
        return Err("读取设备安装信息超时（设备可能已离线）".into());
    }
    if let Some(e) = &out.spawn_error {
        return Err(format!("无法启动 adb：{e}"));
    }
    let combined = out.combined();
    let lower_all = combined.to_ascii_lowercase();
    if lower_all.contains("unable to find package")
        || lower_all.contains("no such package")
        || lower_all.contains("unknown package")
        || lower_all.contains("package not found")
    {
        return Ok(None);
    }
    if combined.trim().is_empty() {
        return if out.ok {
            Ok(None)
        } else {
            Err("读取安装信息失败：adb 没有返回内容".into())
        };
    }
    if !out.ok && out.stdout.trim().is_empty() {
        return Err(format!(
            "读取安装信息失败：{}",
            combined.lines().next().unwrap_or("adb 返回错误").trim()
        ));
    }
    let text = out.stdout;
    let mut version_code: Option<u64> = None;
    let mut version_name: Option<String> = None;
    for line in text.lines() {
        let l = line.trim();
        if let Some(pos) = l.find("versionCode=") {
            let rest = &l[pos + "versionCode=".len()..];
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(v) = digits.parse::<u64>() {
                version_code = Some(v);
            }
        }
        if version_name.is_none() {
            if let Some(pos) = l.find("versionName=") {
                let rest = &l[pos + "versionName=".len()..];
                let name: String = rest.chars().take_while(|c| !c.is_whitespace()).collect();
                if !name.is_empty() {
                    version_name = Some(name);
                }
            }
        }
        if version_code.is_some() && version_name.is_some() {
            break;
        }
    }
    match version_code {
        Some(vc) => Ok(Some(InstalledPackage {
            version_code: vc,
            version_name,
        })),
        None => {
            // Some ROMs print a one-line message for a missing package without
            // the standard wording; anything else is treated as unreadable.
            if lower_all.contains("not found") || lower_all.contains("does not exist") {
                Ok(None)
            } else {
                Err(format!(
                    "无法解析设备返回的安装信息：{}",
                    text.lines().next().unwrap_or("（空）").trim()
                ))
            }
        }
    }
}

/// Launches an app through its launcher component (`pkg/Activity`).
pub async fn launch_component(adb: &Path, serial: &str, component: &str) -> (bool, String) {
    let out = run(
        adb,
        &["-s", serial, "shell", "am", "start", "-n", component],
        Duration::from_secs(8),
    )
    .await;
    if out.timed_out {
        return (false, "启动应用超时".into());
    }
    let text = out.combined();
    let lower = text.to_ascii_lowercase();
    if lower.contains("error") || lower.contains("exception") || lower.contains("does not exist") {
        return (false, format!("启动失败：{text}"));
    }
    (out.ok, text)
}

#[allow(dead_code)]
pub async fn force_stop(adb: &Path, serial: &str, package: &str) -> (bool, String) {
    let out = run(
        adb,
        &["-s", serial, "shell", "am", "force-stop", package],
        Duration::from_secs(6),
    )
    .await;
    (out.ok && !out.timed_out, out.combined())
}
