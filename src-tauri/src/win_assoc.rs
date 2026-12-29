//! Per-user Windows file associations for APK / split bundles.
//!
//! Registers a ProgID (`APKInstallerRS`), a `RegisteredApplications`
//! capability entry and an `Applications\apk-installer-rs.exe` entry so that
//! Explorer's "Open with" dialog lists this app, and sets the per-user
//! extension defaults when Windows has no UserChoice override.
//!
//! Everything is written under HKEY_CURRENT_USER only — no admin rights, no
//! changes to machine-wide associations. Windows 10/11 protects the
//! `UserChoice` hash, so if another app was already chosen as the default the
//! user may still need to pick "APK 安装器" once in Explorer's "Open with"
//! dialog; `effective_is_ours` reports the real effective default.

use serde::Serialize;
use std::path::Path;
use winreg::enums::*;
use winreg::RegKey;

pub const PROG_ID: &str = "APKInstallerRS";
pub const APP_KEY_NAME: &str = "apk-installer-rs.exe";
/// Includes `.apk.1` / `.apk.1s` — WeChat saves received APK files with a `.1`
/// suffix (`.apk.2`, `.apk.3`, ... for further copies, and `.apk.1s` in some
/// WeChat versions; all accepted by the parser too).
pub const EXTENSIONS: [&str; 6] = [".apk", ".apk.1", ".apk.1s", ".apks", ".xapk", ".apkm"];

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FileAssocStatus {
    /// True when our ProgID's open command points at the current executable.
    pub registered: bool,
    pub exe_path: String,
    pub command: Option<String>,
    /// Extensions for which our app is registered (OpenWithProgids or default).
    pub extensions: Vec<String>,
    /// Extensions whose per-user (HKCU\Software\Classes) default is our ProgID.
    pub default_extensions: Vec<String>,
    /// Executable Windows reports as the effective handler for `.apk`.
    pub effective_default: Option<String>,
    /// True when Windows would actually open `.apk` with this executable.
    pub effective_is_ours: bool,
}

fn current_exe_string() -> Result<String, String> {
    std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .map_err(|e| format!("无法获取当前程序路径：{e}"))
}

fn same_exe(a: &str, b: &str) -> bool {
    let na = std::path::Path::new(a.trim().trim_matches('"'));
    let nb = std::path::Path::new(b.trim().trim_matches('"'));
    match (std::fs::canonicalize(na), std::fs::canonicalize(nb)) {
        (Ok(x), Ok(y)) => x.to_string_lossy().eq_ignore_ascii_case(&y.to_string_lossy()),
        _ => a.trim().trim_matches('"').eq_ignore_ascii_case(b.trim().trim_matches('"')),
    }
}

#[cfg(windows)]
fn sh_change_notify() {
    #[link(name = "shell32")]
    extern "system" {
        fn SHChangeNotify(w_event_id: i32, u_flags: u32, dw_item1: *const core::ffi::c_void, dw_item2: *const core::ffi::c_void);
    }
    // SHCNE_ASSOCCHANGED = 0x08000000, SHCNF_IDLIST = 0
    unsafe { SHChangeNotify(0x0800_0000, 0, std::ptr::null(), std::ptr::null()) };
}

#[cfg(windows)]
fn assoc_query_executable(ext: &str) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "shlwapi")]
    extern "system" {
        fn AssocQueryStringW(
            flags: u32,
            str_: u32,
            psz_assoc: *const u16,
            psz_extra: *const u16,
            psz_out: *mut u16,
            pcch_out: *mut u32,
        ) -> i32;
    }
    let ext_w: Vec<u16> = std::ffi::OsStr::new(ext).encode_wide().chain(std::iter::once(0)).collect();
    let mut size: u32 = 1024;
    let mut buf = vec![0u16; size as usize];
    // ASSOCF_NONE = 0, ASSOCSTR_EXECUTABLE = 2
    let hr = unsafe { AssocQueryStringW(0, 2, ext_w.as_ptr(), std::ptr::null(), buf.as_mut_ptr(), &mut size) };
    if hr != 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    if len == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..len]))
}

pub fn status() -> FileAssocStatus {
    let exe = current_exe_string().unwrap_or_default();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let command: Option<String> = hkcu
        .open_subkey(format!("Software\\Classes\\{PROG_ID}\\shell\\open\\command"))
        .ok()
        .and_then(|k| k.get_value::<String, _>("").ok());
    let registered = command.as_deref().map(|c| same_exe(&exe, c.split("\" \"").next().unwrap_or(""))).unwrap_or(false);

    let mut extensions = Vec::new();
    let mut default_extensions = Vec::new();
    for ext in EXTENSIONS {
        let mut found = false;
        if let Ok(k) = hkcu.open_subkey(format!("Software\\Classes\\{ext}\\OpenWithProgids")) {
            if k.get_value::<String, _>(PROG_ID).is_ok() {
                found = true;
            }
        }
        if let Ok(k) = hkcu.open_subkey(format!("Software\\Classes\\{ext}")) {
            if let Ok(def) = k.get_value::<String, _>("") {
                if def == PROG_ID {
                    found = true;
                    default_extensions.push(ext.to_string());
                }
            }
        }
        if found {
            extensions.push(ext.to_string());
        }
    }

    let effective_default = assoc_query_executable(".apk");
    let effective_is_ours = effective_default.as_deref().map(|e| same_exe(&exe, e)).unwrap_or(false);

    FileAssocStatus {
        registered,
        exe_path: exe,
        command,
        extensions,
        default_extensions,
        effective_default,
        effective_is_ours,
    }
}

pub fn register() -> Result<FileAssocStatus, String> {
    let exe = current_exe_string()?;
    if !Path::new(&exe).is_file() {
        return Err("找不到当前程序文件".into());
    }
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let command = format!("\"{exe}\" \"%1\"");
    let icon = format!("\"{exe}\",0");

    let (k, _) = hkcu
        .create_subkey(format!("Software\\Classes\\{PROG_ID}"))
        .map_err(|e| format!("写入注册表失败：{e}"))?;
    k.set_value("", &"APK 安装包").map_err(|e| format!("写入注册表失败：{e}"))?;
    k.set_value("FriendlyTypeName", &"APK 安装包").map_err(|e| format!("写入注册表失败：{e}"))?;
    drop(k);

    let (k, _) = hkcu
        .create_subkey(format!("Software\\Classes\\{PROG_ID}\\DefaultIcon"))
        .map_err(|e| format!("写入注册表失败：{e}"))?;
    k.set_value("", &icon).map_err(|e| format!("写入注册表失败：{e}"))?;
    drop(k);

    let (k, _) = hkcu
        .create_subkey(format!("Software\\Classes\\{PROG_ID}\\shell\\open\\command"))
        .map_err(|e| format!("写入注册表失败：{e}"))?;
    k.set_value("", &command).map_err(|e| format!("写入注册表失败：{e}"))?;
    drop(k);

    // Capabilities (Settings → Default apps / "Open with" listing).
    let cap_path = format!("Software\\Classes\\{PROG_ID}\\Capabilities");
    let (cap, _) = hkcu.create_subkey(&cap_path).map_err(|e| format!("写入注册表失败：{e}"))?;
    cap.set_value("ApplicationName", &"APK 安装器").map_err(|e| format!("写入注册表失败：{e}"))?;
    cap.set_value("ApplicationDescription", &"使用 APK 安装器打开并安装 Android 安装包（APK / 微信 .apk.1 / .apk.1s / APKS / XAPK / APKM）")
        .map_err(|e| format!("写入注册表失败：{e}"))?;
    cap.set_value("ApplicationIcon", &icon).map_err(|e| format!("写入注册表失败：{e}"))?;
    drop(cap);
    let (fa, _) = hkcu
        .create_subkey(format!("{cap_path}\\FileAssociations"))
        .map_err(|e| format!("写入注册表失败：{e}"))?;
    for ext in EXTENSIONS {
        fa.set_value(ext, &PROG_ID).map_err(|e| format!("写入注册表失败：{e}"))?;
    }
    drop(fa);

    let (ra, _) = hkcu
        .create_subkey("Software\\RegisteredApplications")
        .map_err(|e| format!("写入注册表失败：{e}"))?;
    ra.set_value(PROG_ID, &cap_path).map_err(|e| format!("写入注册表失败：{e}"))?;
    drop(ra);

    // Explorer "Open with" application entry.
    let app_path = format!("Software\\Classes\\Applications\\{APP_KEY_NAME}");
    let (ak, _) = hkcu.create_subkey(&app_path).map_err(|e| format!("写入注册表失败：{e}"))?;
    ak.set_value("FriendlyAppName", &"APK 安装器").map_err(|e| format!("写入注册表失败：{e}"))?;
    drop(ak);
    let (k, _) = hkcu
        .create_subkey(format!("{app_path}\\DefaultIcon"))
        .map_err(|e| format!("写入注册表失败：{e}"))?;
    k.set_value("", &icon).map_err(|e| format!("写入注册表失败：{e}"))?;
    drop(k);
    let (k, _) = hkcu
        .create_subkey(format!("{app_path}\\shell\\open\\command"))
        .map_err(|e| format!("写入注册表失败：{e}"))?;
    k.set_value("", &command).map_err(|e| format!("写入注册表失败：{e}"))?;
    drop(k);
    let (st, _) = hkcu
        .create_subkey(format!("{app_path}\\SupportedTypes"))
        .map_err(|e| format!("写入注册表失败：{e}"))?;
    for ext in EXTENSIONS {
        st.set_value(ext, &"").map_err(|e| format!("写入注册表失败：{e}"))?;
    }
    drop(st);

    for ext in EXTENSIONS {
        let (k, _) = hkcu
            .create_subkey(format!("Software\\Classes\\{ext}\\OpenWithProgids"))
            .map_err(|e| format!("写入注册表失败：{e}"))?;
        k.set_value(PROG_ID, &"").map_err(|e| format!("写入注册表失败：{e}"))?;
        drop(k);
        let (k, _) = hkcu
            .create_subkey(format!("Software\\Classes\\{ext}"))
            .map_err(|e| format!("写入注册表失败：{e}"))?;
        k.set_value("", &PROG_ID).map_err(|e| format!("写入注册表失败：{e}"))?;
        drop(k);
    }

    sh_change_notify();
    crate::logger::info(&format!("file associations registered for {exe}"));
    Ok(status())
}

pub fn unregister() -> Result<FileAssocStatus, String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let _ = hkcu.delete_subkey_all(format!("Software\\Classes\\{PROG_ID}"));
    let _ = hkcu.delete_subkey_all(format!("Software\\Classes\\Applications\\{APP_KEY_NAME}"));
    if let Ok(ra) = hkcu.open_subkey_with_flags("Software\\RegisteredApplications", KEY_SET_VALUE) {
        let _ = ra.delete_value(PROG_ID);
    }
    for ext in EXTENSIONS {
        if let Ok(k) = hkcu.open_subkey_with_flags(format!("Software\\Classes\\{ext}\\OpenWithProgids"), KEY_SET_VALUE) {
            let _ = k.delete_value(PROG_ID);
        }
        if let Ok(k) = hkcu.open_subkey_with_flags(format!("Software\\Classes\\{ext}"), KEY_SET_VALUE | KEY_QUERY_VALUE) {
            if let Ok(def) = k.get_value::<String, _>("") {
                if def == PROG_ID {
                    let _ = k.delete_value("");
                }
            }
        }
    }
    sh_change_notify();
    crate::logger::info("file associations unregistered");
    Ok(status())
}
