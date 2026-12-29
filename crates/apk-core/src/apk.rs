//! Pure-Rust APK inspector. Handles single APKs and the common split-package
//! containers (.apks / .xapk / .apkm, which are ZIP files with root-level APKs).

use crate::arsc::ResourceTable;
use crate::axml::{parse_axml, StringPool, XmlAttr, XmlDocument, XmlElement};
use base64::Engine;
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use zip::ZipArchive;

const MAX_MANIFEST: u64 = 32 * 1024 * 1024;
const MAX_ARSC: u64 = 256 * 1024 * 1024;
const MAX_ICON: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitApk {
    pub name: String,
    pub split_name: String,
    pub path: String,
    pub size: u64,
}

/// Xposed / LSPosed module metadata detected from the manifest `<meta-data>`
/// entries (`xposedmodule`, `xposeddescription`, `xposedminversion`,
/// `xposedscope`) and the legacy `assets/xposed_init` entry class list.
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct XposedInfo {
    /// "xposed" for a declared module (Xposed / LSPosed / LSPatch compatible),
    /// "legacy" when only the old `assets/xposed_init` marker is present.
    pub kind: String,
    pub declared: bool,
    pub has_init_asset: bool,
    pub description: Option<String>,
    pub min_version: Option<String>,
    /// Package names listed in `xposedscope` (when it is an `@array/...`).
    pub scope: Vec<String>,
    /// Class names listed in `assets/xposed_init` (one per line).
    pub init_entries: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApkInfo {
    pub app_name: String,
    pub package_name: String,
    pub version_name: String,
    pub version_code: u64,
    pub min_sdk: u32,
    pub target_sdk: u32,
    pub compile_sdk: Option<u32>,
    pub launchable_activity: Option<String>,
    pub permissions: Vec<String>,
    pub features: Vec<String>,
    pub abis: Vec<String>,
    pub icon_data_url: Option<String>,
    pub package_size: u64,
    pub base_size: u64,
    pub split_name: Option<String>,
    pub is_split: bool,
    pub is_bundle: bool,
    pub splits: Vec<SplitApk>,
    pub base_path: String,
    pub package_path: String,
    pub warnings: Vec<String>,
    /// Present when the APK looks like an Xposed / LSPosed module.
    pub xposed: Option<XposedInfo>,
}

#[derive(Debug, Clone)]
enum LabelValue {
    Text(String),
    Ref(u32),
}

#[derive(Debug, Default)]
struct RawManifest {
    package_name: String,
    version_code: u64,
    version_name: Option<String>,
    min_sdk: Option<u32>,
    target_sdk: Option<u32>,
    compile_sdk: Option<u32>,
    label: Option<LabelValue>,
    icon_ref: Option<u32>,
    round_icon_ref: Option<u32>,
    launchable_activity: Option<String>,
    permissions: Vec<String>,
    features: Vec<String>,
    split_name: Option<String>,
}

/// Guess the API level for a preview-codename (e.g. "S" -> 31).
fn codename_to_sdk(name: &str) -> Option<u32> {
    let n = name.trim();
    match n {
        "Cupcake" => Some(3),
        "Donut" => Some(4),
        "Eclair" => Some(5),
        "Froyo" => Some(8),
        "Gingerbread" => Some(9),
        "Honeycomb" => Some(11),
        "IceCreamSandwich" => Some(14),
        "JellyBean" => Some(16),
        "KitKat" => Some(19),
        "Lollipop" => Some(21),
        "Marshmallow" => Some(23),
        "Nougat" => Some(24),
        "Oreo" => Some(26),
        "Pie" => Some(28),
        "Q" => Some(29),
        "R" => Some(30),
        "S" | "S_V2" => Some(31),
        "Tiramisu" => Some(33),
        "T" => Some(33),
        "UpsideDownCake" => Some(34),
        "U" => Some(34),
        "VanillaIceCream" => Some(35),
        "V" => Some(35),
        "Baklava" => Some(36),
        "B" => Some(36),
        _ => n.parse::<u32>().ok(),
    }
}

fn attr_string(attr: &XmlAttr, pool: &StringPool) -> Option<String> {
    attr.as_string(pool)
}

fn sdk_from_attr(attr: &XmlAttr, pool: &StringPool) -> Option<u32> {
    match attr.data_type {
        crate::axml::TYPE_INT_DEC | crate::axml::TYPE_INT_HEX => Some(attr.data),
        crate::axml::TYPE_STRING => pool.get(attr.data).and_then(codename_to_sdk),
        _ => attr
            .raw
            .as_deref()
            .and_then(codename_to_sdk)
            .or_else(|| attr.as_u64(pool).map(|v| v as u32)),
    }
}

fn normalize_component(package: &str, raw: &str) -> String {
    let name = raw.trim();
    if name.is_empty() {
        return String::new();
    }
    if name.starts_with('.') {
        format!("{package}{name}")
    } else if !name.contains('.') {
        format!("{package}.{name}")
    } else {
        name.to_string()
    }
}

fn filter_is_launcher(filter: &XmlElement, pool: &StringPool) -> bool {
    let mut has_main = false;
    let mut has_launcher = false;
    for child in &filter.children {
        if child.name == "action" {
            if let Some(a) = child.attr("name") {
                if attr_string(a, pool).as_deref() == Some("android.intent.action.MAIN") {
                    has_main = true;
                }
            }
        } else if child.name == "category" {
            if let Some(a) = child.attr("name") {
                if attr_string(a, pool).as_deref() == Some("android.intent.category.LAUNCHER") {
                    has_launcher = true;
                }
            }
        }
    }
    has_main && has_launcher
}

fn find_launcher(package: &str, application: &XmlElement, pool: &StringPool) -> Option<String> {
    for child in &application.children {
        if child.name != "activity" && child.name != "activity-alias" {
            continue;
        }
        if let Some(enabled) = child.attr("enabled") {
            if enabled.data_type == crate::axml::TYPE_INT_BOOLEAN && enabled.data == 0 {
                continue;
            }
            if enabled.raw.as_deref() == Some("false") {
                continue;
            }
        }
        let is_launcher = child
            .children_named("intent-filter")
            .any(|f| filter_is_launcher(f, pool));
        if !is_launcher {
            continue;
        }
        let name_attr = if child.name == "activity-alias" {
            child.attr("targetActivity").or_else(|| child.attr("name"))
        } else {
            child.attr("name")
        };
        if let Some(raw) = name_attr.and_then(|a| attr_string(a, pool)) {
            let component = normalize_component(package, &raw);
            if !component.is_empty() {
                return Some(component);
            }
        }
    }
    None
}

fn parse_manifest(doc: &XmlDocument) -> Result<RawManifest, String> {
    let pool = &doc.pool;
    let root = &doc.root;
    if root.name != "manifest" {
        return Err(format!("AndroidManifest 根元素异常: {}", root.name));
    }
    let mut raw = RawManifest::default();
    raw.package_name = root
        .attr("package")
        .and_then(|a| attr_string(a, pool))
        .unwrap_or_default();
    if let Some(a) = root.attr("versionCode") {
        raw.version_code = a.as_u64(pool).unwrap_or(0);
    }
    if let Some(a) = root.attr("versionCodeMajor") {
        let major = a.as_u64(pool).unwrap_or(0);
        if major > 0 {
            raw.version_code |= major << 32;
        }
    }
    if let Some(a) = root.attr("versionName") {
        if let Some(id) = a.as_reference() {
            raw.version_name = Some(format!("@0x{id:08x}"));
        } else {
            raw.version_name = attr_string(a, pool);
        }
    }
    if let Some(a) = root.attr("compileSdkVersion") {
        raw.compile_sdk = a.as_u64(pool).map(|v| v as u32);
    }
    if let Some(split) = root.attr("split").and_then(|a| attr_string(a, pool)) {
        let s = split.trim().to_string();
        if !s.is_empty() {
            raw.split_name = Some(s);
        }
    }
    if let Some(uses_sdk) = root.child("uses-sdk") {
        if let Some(a) = uses_sdk.attr("minSdkVersion") {
            raw.min_sdk = sdk_from_attr(a, pool);
        }
        if let Some(a) = uses_sdk.attr("targetSdkVersion") {
            raw.target_sdk = sdk_from_attr(a, pool);
        }
    }
    if let Some(app) = root.child("application") {
        if let Some(a) = app.attr("label") {
            if let Some(id) = a.as_reference() {
                raw.label = Some(LabelValue::Ref(id));
            } else if let Some(text) = attr_string(a, pool) {
                if !text.is_empty() {
                    raw.label = Some(LabelValue::Text(text));
                }
            }
        }
        if let Some(a) = app.attr("icon") {
            raw.icon_ref = a.as_reference();
        }
        if let Some(a) = app.attr("roundIcon") {
            raw.round_icon_ref = a.as_reference();
        }
        raw.launchable_activity = find_launcher(&raw.package_name, app, pool);
    }
    for child in &root.children {
        match child.name.as_str() {
            "uses-permission" | "uses-permission-sdk-23" | "uses-permission-sdk-m" => {
                if let Some(name) = child.attr("name").and_then(|a| attr_string(a, pool)) {
                    if !name.is_empty() && !raw.permissions.contains(&name) {
                        raw.permissions.push(name);
                    }
                }
            }
            "uses-feature" => {
                let feature = child
                    .attr("name")
                    .and_then(|a| attr_string(a, pool))
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        child.attr("glEsVersion").and_then(|a| {
                            let v = a.data;
                            if v == 0 {
                                None
                            } else {
                                Some(format!("OpenGL ES {}.{}", v >> 16, v & 0xffff))
                            }
                        })
                    });
                if let Some(f) = feature {
                    if !raw.features.contains(&f) {
                        raw.features.push(f);
                    }
                }
            }
            _ => {}
        }
    }
    if raw.target_sdk.is_none() {
        raw.target_sdk = raw.min_sdk;
    }
    if raw.min_sdk.is_none() {
        raw.min_sdk = Some(1);
    }
    Ok(raw)
}

fn read_zip_entry(archive: &mut ZipArchive<File>, name: &str, limit: u64) -> Option<Vec<u8>> {
    let entry = archive.by_name(name).ok()?;
    if entry.size() > limit {
        return None;
    }
    let mut buf = Vec::with_capacity(entry.size().min(8 * 1024 * 1024) as usize);
    let mut entry = entry;
    entry.read_to_end(&mut buf).ok()?;
    Some(buf)
}

fn density_from_path(path: &str) -> u16 {
    let p = path.to_ascii_lowercase();
    if p.contains("xxxhdpi") {
        640
    } else if p.contains("xxhdpi") {
        480
    } else if p.contains("xhdpi") {
        320
    } else if p.contains("hdpi") {
        240
    } else if p.contains("mdpi") {
        160
    } else if p.contains("ldpi") {
        120
    } else {
        0
    }
}

fn mime_of(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        Some("image/png")
    } else if data.len() > 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        Some("image/webp")
    } else if data.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if data.starts_with(b"GIF8") {
        Some("image/gif")
    } else {
        None
    }
}

fn icon_rank(path: &str) -> (u8, u16, usize) {
    let lower = path.to_ascii_lowercase();
    let stem = Path::new(&lower)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let exact = if stem == "ic_launcher" {
        3
    } else if stem.contains("ic_launcher") || stem.contains("app_icon") || stem.contains("launcher") {
        2
    } else if stem.contains("icon") {
        1
    } else {
        0
    };
    let density = density_from_path(&lower);
    let in_mipmap = if lower.starts_with("res/mipmap") { 1 } else { 0 };
    let _ = in_mipmap;
    (exact, density, usize::MAX - lower.len())
}

fn pick_icon(
    archive: &mut ZipArchive<File>,
    names: &[String],
    table: Option<&ResourceTable>,
    raw: &RawManifest,
) -> Option<String> {
    let mut candidates: Vec<(u16, String)> = Vec::new();
    if let Some(table) = table {
        for icon_ref in [raw.icon_ref, raw.round_icon_ref].into_iter().flatten() {
            for (density, path) in table.resolve_paths(icon_ref) {
                if names.iter().any(|n| n == &path) {
                    candidates.push((density.max(density_from_path(&path)), path));
                }
            }
            if !candidates.is_empty() {
                break;
            }
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in &candidates {
        if let Some(bytes) = read_zip_entry(archive, path, MAX_ICON as u64) {
            if bytes.len() <= MAX_ICON {
                if let Some(mime) = mime_of(&bytes) {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                    return Some(format!("data:{mime};base64,{b64}"));
                }
            }
        }
    }

    // Fallback: scan for launcher-looking raster images (covers adaptive
    // icons whose mipmap entry is an XML bag, and tables we failed to read).
    let mut raster: Vec<(u8, u16, usize, String)> = names
        .iter()
        .filter(|n| {
            let l = n.to_ascii_lowercase();
            l.ends_with(".png") || l.ends_with(".webp") || l.ends_with(".jpg") || l.ends_with(".jpeg")
        })
        .filter(|n| n.starts_with("res/"))
        .map(|n| {
            let (exact, density, len_score) = icon_rank(n);
            (exact, density, len_score, n.clone())
        })
        .collect();
    raster.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| b.2.cmp(&a.2))
    });
    for (exact, _, _, path) in raster {
        if exact == 0 {
            // Only fall back to arbitrary images if they live in a mipmap dir.
            if !path.to_ascii_lowercase().starts_with("res/mipmap") {
                continue;
            }
        }
        if let Some(bytes) = read_zip_entry(archive, &path, MAX_ICON as u64) {
            if bytes.len() <= MAX_ICON {
                if let Some(mime) = mime_of(&bytes) {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                    return Some(format!("data:{mime};base64,{b64}"));
                }
            }
        }
    }
    None
}

fn resolve_meta_value(attr: &XmlAttr, pool: &StringPool, table: Option<&ResourceTable>) -> Option<String> {
    if let Some(id) = attr.as_reference() {
        return table.and_then(|t| t.resolve_string(id));
    }
    attr.as_string(pool)
}

fn detect_xposed(
    doc: &XmlDocument,
    table: Option<&ResourceTable>,
    archive: &mut ZipArchive<File>,
    names: &[String],
) -> Option<XposedInfo> {
    let app = doc.root.child("application")?;
    let mut declared = false;
    let mut description: Option<String> = None;
    let mut min_version: Option<String> = None;
    let mut scope: Vec<String> = Vec::new();

    for meta in app.children_named("meta-data") {
        let Some(name) = meta.attr("name").and_then(|a| a.as_string(&doc.pool)) else {
            continue;
        };
        // `android:value` holds literals/string refs; `android:resource` holds
        // a reference, e.g. the `@array/xposed_scope` of an Xposed module.
        let Some(value_attr) = meta.attr("value").or_else(|| meta.attr("resource")) else {
            continue;
        };
        match name.trim() {
            "xposedmodule" => {
                if let Some(v) = resolve_meta_value(value_attr, &doc.pool, table) {
                    if matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes") {
                        declared = true;
                    }
                }
            }
            "xposeddescription" => {
                description = resolve_meta_value(value_attr, &doc.pool, table)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
            "xposedminversion" => {
                min_version = resolve_meta_value(value_attr, &doc.pool, table)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
            "xposedscope" => {
                if let Some(id) = value_attr.as_reference() {
                    if let Some(t) = table {
                        scope = t.resolve_array(id);
                    }
                }
                if scope.is_empty() {
                    if let Some(s) = resolve_meta_value(value_attr, &doc.pool, table) {
                        if !s.starts_with("@0x") {
                            scope = s
                                .split(|c: char| c == ',' || c == ';' || c == ' ' || c == '\n' || c == '\r')
                                .map(|x| x.trim().to_string())
                                .filter(|x| !x.is_empty())
                                .collect();
                        }
                    }
                }
            }
            _ => {}
        }
    }

    let has_init_asset = names.iter().any(|n| n == "assets/xposed_init");
    let mut init_entries: Vec<String> = Vec::new();
    if has_init_asset {
        if let Some(bytes) = read_zip_entry(archive, "assets/xposed_init", 512 * 1024) {
            let text = String::from_utf8_lossy(&bytes);
            for line in text.lines() {
                let l = line.split('#').next().unwrap_or("").trim();
                if !l.is_empty() && init_entries.len() < 64 {
                    init_entries.push(l.to_string());
                }
            }
        }
    }

    if !declared && !has_init_asset {
        return None;
    }
    // De-duplicate scope package names while keeping their declared order.
    let mut seen: BTreeSet<String> = BTreeSet::new();
    scope.retain(|s| !s.is_empty() && !s.starts_with("@0x") && seen.insert(s.clone()));

    Some(XposedInfo {
        kind: if declared { "xposed".into() } else { "legacy".into() },
        declared,
        has_init_asset,
        description,
        min_version,
        scope,
        init_entries,
    })
}

fn inspect_single(path: &Path) -> Result<ApkInfo, String> {
    let file = File::open(path).map_err(|e| format!("无法打开安装包: {e}"))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("不是有效的 APK/ZIP 文件: {e}"))?;
    let names: Vec<String> = archive.file_names().map(|s| s.to_string()).collect();

    let manifest_bytes = read_zip_entry(&mut archive, "AndroidManifest.xml", MAX_MANIFEST)
        .ok_or_else(|| "安装包缺少 AndroidManifest.xml（不是有效的 APK）".to_string())?;
    let doc = parse_axml(&manifest_bytes)?;
    let raw = parse_manifest(&doc)?;
    if raw.package_name.is_empty() {
        return Err("无法从 AndroidManifest 中读取包名".into());
    }

    let table = read_zip_entry(&mut archive, "resources.arsc", MAX_ARSC).and_then(|bytes| {
        ResourceTable::parse(&bytes).ok()
    });

    // versionName may be a resource reference.
    let version_name = match raw.version_name.as_deref() {
        Some(s) if s.starts_with("@0x") => {
            let id = u32::from_str_radix(&s[3..], 16).unwrap_or(0);
            table
                .as_ref()
                .and_then(|t| t.resolve_string(id))
                .unwrap_or_else(|| raw.version_code.to_string())
        }
        Some(s) if !s.is_empty() => s.to_string(),
        _ => raw.version_code.to_string(),
    };

    let app_name = match &raw.label {
        Some(LabelValue::Ref(id)) => table
            .as_ref()
            .and_then(|t| t.resolve_string(*id))
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| fallback_name(&raw.package_name)),
        Some(LabelValue::Text(s)) => s.clone(),
        None => fallback_name(&raw.package_name),
    };

    let icon_data_url = pick_icon(&mut archive, &names, table.as_ref(), &raw);
    let xposed = detect_xposed(&doc, table.as_ref(), &mut archive, &names);

    let mut abis: BTreeSet<String> = BTreeSet::new();
    for n in &names {
        if let Some(rest) = n.strip_prefix("lib/") {
            if let Some((abi, _)) = rest.split_once('/') {
                if !abi.is_empty() {
                    abis.insert(abi.to_string());
                }
            }
        }
    }

    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let package_path = path.to_string_lossy().to_string();

    Ok(ApkInfo {
        app_name,
        package_name: raw.package_name.clone(),
        version_name,
        version_code: raw.version_code,
        min_sdk: raw.min_sdk.unwrap_or(1),
        target_sdk: raw.target_sdk.unwrap_or(1),
        compile_sdk: raw.compile_sdk,
        launchable_activity: raw.launchable_activity.clone(),
        permissions: raw.permissions.clone(),
        features: raw.features.clone(),
        abis: abis.into_iter().collect(),
        icon_data_url,
        package_size: size,
        base_size: size,
        split_name: raw.split_name.clone(),
        is_split: raw.split_name.is_some(),
        is_bundle: false,
        splits: Vec::new(),
        base_path: package_path.clone(),
        package_path,
        warnings: Vec::new(),
        xposed,
    })
}

fn fallback_name(package: &str) -> String {
    package
        .rsplit('.')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(package)
        .to_string()
}

fn sanitize_file_name(name: &str) -> String {
    Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("split.apk")
        .chars()
        .map(|c| if std::path::is_separator(c) || c == ':' { '_' } else { c })
        .collect()
}

fn new_bundle_temp_dir() -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    std::env::temp_dir()
        .join("apk-installer-rs")
        .join(format!("bundle-{}-{stamp}", std::process::id()))
}

/// Inspects an APK or a split-package container.
pub fn inspect(path: &str) -> Result<ApkInfo, String> {
    let p = Path::new(path);
    if !p.is_file() {
        return Err(format!("文件不存在: {path}"));
    }
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "apk" {
        return inspect_single(p);
    }

    // Split-package container (.apks / .xapk / .apkm), a WeChat `.apk.1` /
    // `.apk.1s` file (which may be a plain APK OR a zip of base.apk + splits),
    // or any zip of APKs.
    let outer = File::open(p).map_err(|e| format!("无法打开安装包: {e}"))?;
    let mut zip = ZipArchive::new(outer).map_err(|e| format!("不是有效的 APK/分包压缩包: {e}"))?;
    // A plain APK renamed with an extra suffix (e.g. WeChat `.apk.1` / `.apk.1s`)
    // has AndroidManifest.xml at the zip root: inspect it as a single APK.
    if zip.file_names().any(|n| n == "AndroidManifest.xml") {
        return inspect_single(p);
    }
    let root_apks: Vec<String> = zip
        .file_names()
        .filter(|n| !n.contains('/') && n.to_ascii_lowercase().ends_with(".apk"))
        .map(|s| s.to_string())
        .collect();
    if root_apks.is_empty() {
        // Maybe the file has a misleading extension but is a plain APK.
        return inspect_single(p);
    }

    let temp_dir = new_bundle_temp_dir();
    std::fs::create_dir_all(&temp_dir).map_err(|e| format!("创建临时目录失败: {e}"))?;
    let mut warnings = Vec::new();
    let mut parsed: Vec<ApkInfo> = Vec::new();
    let mut first_error: Option<String> = None;

    for entry_name in &root_apks {
        let out_path = temp_dir.join(sanitize_file_name(entry_name));
        let copied = (|| -> Result<(), String> {
            let mut entry = zip
                .by_name(entry_name)
                .map_err(|e| format!("读取 {entry_name} 失败: {e}"))?;
            let mut out = File::create(&out_path).map_err(|e| format!("写入临时文件失败: {e}"))?;
            std::io::copy(&mut entry, &mut out).map_err(|e| format!("解压失败: {e}"))?;
            Ok(())
        })();
        if let Err(e) = copied {
            warnings.push(format!("{entry_name}: {e}"));
            continue;
        }
        match inspect_single(&out_path) {
            Ok(mut info) => {
                info.package_size = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
                parsed.push(info);
            }
            Err(e) => {
                warnings.push(format!("{entry_name}: {e}"));
                if first_error.is_none() {
                    first_error = Some(e);
                }
            }
        }
    }

    if parsed.is_empty() {
        return Err(first_error.unwrap_or_else(|| "压缩包内没有可解析的 APK".into()));
    }

    let mut packages: BTreeSet<String> = BTreeSet::new();
    for item in &parsed {
        packages.insert(item.package_name.clone());
    }
    if packages.len() > 1 {
        return Err(format!(
            "安装包内包含多个不同包名的应用（{}），无法作为一次安装处理",
            packages.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }

    let (bases, splits): (Vec<ApkInfo>, Vec<ApkInfo>) = parsed.into_iter().partition(|i| i.split_name.is_none());
    if bases.is_empty() {
        return Err("分包安装包内只有 split APK，缺少 base APK".into());
    }
    if bases.len() > 1 {
        return Err("分包安装包内存在多个 base APK".into());
    }
    let mut base = bases.into_iter().next().unwrap();
    let base_vc = base.version_code;
    for s in splits {
        // Only attach splits that correspond to the same build of the app.
        if base_vc == 0 || s.version_code == base_vc {
            base.splits.push(SplitApk {
                name: sanitize_file_name(
                    Path::new(&s.base_path)
                        .file_name()
                        .and_then(|x| x.to_str())
                        .unwrap_or("split.apk"),
                ),
                split_name: s.split_name.clone().unwrap_or_default(),
                size: s.base_size,
                path: s.base_path.clone(),
            });
        } else {
            warnings.push(format!(
                "忽略版本不一致的 split: {} (versionCode {} != {})",
                s.split_name.as_deref().unwrap_or("?"),
                s.version_code,
                base_vc
            ));
        }
    }
    base.is_bundle = !base.splits.is_empty();
    base.is_split = false;
    base.package_path = path.to_string();
    base.warnings = warnings;
    Ok(base)
}

/// Removes extracted bundle temp files. Safe to call on exit.
pub fn cleanup_temp() {
    let dir = std::env::temp_dir().join("apk-installer-rs");
    if dir.exists() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// WeChat saves received APKs as `<name>.apk.1` (and `.apk.2`, `.apk.3`, ... for
/// further copies), and some WeChat versions / files use `<name>.apk.1s`
/// (digits followed by a trailing `s`). `Path::extension()` only sees the
/// trailing part, so check the stem as well. Returns true for
/// `<anything>.apk.<digits>` or `<anything>.apk.<digits>s` (case-insensitive).
fn is_wechat_apk_backup(path: &Path) -> bool {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let lower = ext.to_ascii_lowercase();
    let core = lower.strip_suffix('s').unwrap_or(&lower);
    if core.is_empty() || !core.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    path.file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase().ends_with(".apk"))
        .unwrap_or(false)
}

pub fn supported_extension(path: &str) -> bool {
    let p = Path::new(path);
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(ext.as_str(), "apk" | "apks" | "xapk" | "apkm") || is_wechat_apk_backup(p)
}

#[cfg(test)]
mod tests {
    use super::supported_extension;

    #[test]
    fn wechat_apk_backup_names_are_supported() {
        for name in [
            "app.apk.1",
            "app.APK.1",
            "app.apk.2",
            "app.apk.12",
            "WeChat_8.0.80(3204).apk.1s",
            "app.APK.1S",
            "app.apk.2s",
            r"C:\Users\me\Documents\WeChat Files\wxid_x\FileStorage\File\2026-12\app.apk.1",
            "dir.apk.1/app.apk.1",
        ] {
            assert!(supported_extension(name), "{name} should be supported");
        }
    }

    #[test]
    fn regular_packages_and_non_packages() {
        for name in ["app.apk", "app.apks", "app.xapk", "app.apkm", "APP.APK"] {
            assert!(supported_extension(name), "{name} should be supported");
        }
        for name in [
            "app.apk.bak",
            "app.apk.",
            "app.apk.x",
            "app.apk.s",
            "app.apk.1ss",
            "app.apk.1s.bak",
            "app.apk1",
            "app.1",
            "app.txt",
            "apk.1",
            "app.apk.1.bak",
        ] {
            assert!(!supported_extension(name), "{name} should NOT be supported");
        }
    }
}
