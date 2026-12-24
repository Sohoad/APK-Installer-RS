//! Minimal `resources.arsc` reader. It indexes every simple resource value
//! (across all configurations) so manifest references such as
//! `@string/app_name` and `@mipmap/ic_launcher` can be resolved without aapt.

use crate::axml::{StringPool, TYPE_INT_BOOLEAN, TYPE_INT_DEC, TYPE_INT_HEX, TYPE_REFERENCE, TYPE_STRING};
use std::collections::HashMap;

const RES_STRING_POOL_TYPE: u16 = 0x0001;
const RES_TABLE_TYPE: u16 = 0x0002;
const RES_TABLE_PACKAGE_TYPE: u16 = 0x0200;
const RES_TABLE_TYPE_TYPE: u16 = 0x0201;

const FLAG_SPARSE: u8 = 0x01;
const FLAG_OFFSET16: u8 = 0x02;
const ENTRY_FLAG_COMPLEX: u16 = 0x0001;
const ENTRY_FLAG_COMPACT: u16 = 0x0008;

#[inline]
fn u8_at(data: &[u8], off: usize) -> Option<u8> {
    data.get(off).copied()
}
#[inline]
fn u16_at(data: &[u8], off: usize) -> Option<u16> {
    data.get(off..off + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}
#[inline]
fn u32_at(data: &[u8], off: usize) -> Option<u32> {
    data.get(off..off + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Config {
    pub language: [u8; 2],
    pub country: [u8; 2],
    pub density: u16,
    pub sdk_version: u16,
}

impl Config {
    pub fn is_default(&self) -> bool {
        self.language == [0, 0] && self.country == [0, 0] && self.density == 0
    }
}

/// One entry of a complex (bag) resource, e.g. an array item.
/// `name` is the map entry's resource id (often an android attr), `data_type`
/// / `data` are the typed Res_value payload.
#[derive(Debug, Clone, Copy)]
pub struct BagItem {
    pub name: u32,
    pub data_type: u8,
    pub data: u32,
}

#[derive(Debug, Clone)]
pub enum EntryValue {
    Simple { data_type: u8, data: u32 },
    Complex(Vec<BagItem>),
}

#[derive(Debug, Clone)]
pub struct TypeChunk {
    pub config: Config,
    pub entries: HashMap<u16, EntryValue>,
}

#[derive(Debug, Clone, Default)]
struct PackageValues {
    // type id -> all configuration variants
    types: HashMap<u8, Vec<TypeChunk>>,
}

#[derive(Debug, Clone, Default)]
pub struct ResourceTable {
    strings: Vec<String>,
    packages: HashMap<u8, PackageValues>,
}

impl ResourceTable {
    pub fn parse(data: &[u8]) -> Result<Self, String> {
        if data.len() < 12 {
            return Err("resources.arsc 太小".into());
        }
        if u16_at(data, 0) != Some(RES_TABLE_TYPE) {
            return Err("resources.arsc 头部类型不匹配".into());
        }
        let header_size = u16_at(data, 2).unwrap_or(12) as usize;
        let total = (u32_at(data, 4).unwrap_or(data.len() as u32) as usize).min(data.len());
        let mut table = ResourceTable::default();
        let mut pos = header_size.max(12);

        while pos + 8 <= total {
            let ctype = u16_at(data, pos).unwrap_or(0);
            let csize = u32_at(data, pos + 4).unwrap_or(0) as usize;
            if csize < 8 || pos + csize > total {
                break;
            }
            match ctype {
                RES_STRING_POOL_TYPE => {
                    if table.strings.is_empty() {
                        if let Ok((pool, _)) = StringPool::parse(data, pos) {
                            table.strings = pool.strings().to_vec();
                        }
                    }
                }
                RES_TABLE_PACKAGE_TYPE => {
                    if let Err(e) = table.parse_package(data, pos, csize) {
                        // A malformed optional package must not kill the whole table.
                        let _ = e;
                    }
                }
                _ => {}
            }
            pos += csize;
        }
        Ok(table)
    }

    fn parse_package(&mut self, data: &[u8], start: usize, size: usize) -> Result<(), String> {
        if size < 284 {
            return Ok(());
        }
        let id = u32_at(data, start + 8).ok_or("package id")? as u8;
        let header_size = u16_at(data, start + 2).ok_or("package header")? as usize;
        let mut pkg = PackageValues::default();
        let mut pos = start + header_size.max(284);
        let end = (start + size).min(data.len());
        while pos + 8 <= end {
            let ctype = u16_at(data, pos).unwrap_or(0);
            let csize = u32_at(data, pos + 4).unwrap_or(0) as usize;
            if csize < 8 || pos + csize > end {
                break;
            }
            if ctype == RES_TABLE_TYPE_TYPE {
                if let Some((type_id, chunk)) = parse_type_chunk(data, pos, csize) {
                    pkg.types.entry(type_id).or_default().push(chunk);
                }
            }
            pos += csize;
        }
        self.packages.insert(id, pkg);
        Ok(())
    }

    fn collect_values(&self, id: u32, depth: u8, out: &mut Vec<(Config, u8, u32)>) {
        if depth > 8 {
            return;
        }
        let pkg_id = (id >> 24) as u8;
        let type_id = ((id >> 16) & 0xff) as u8;
        let entry_idx = (id & 0xffff) as u16;
        let Some(pkg) = self.packages.get(&pkg_id) else {
            return;
        };
        let Some(chunks) = pkg.types.get(&type_id) else {
            return;
        };
        for chunk in chunks {
            let Some(value) = chunk.entries.get(&entry_idx) else {
                continue;
            };
            match value {
                EntryValue::Complex(_) => {}
                EntryValue::Simple { data_type, data } => match *data_type {
                    TYPE_REFERENCE => {
                        if *data != 0 {
                            self.collect_values(*data, depth + 1, out);
                        }
                    }
                    _ => out.push((chunk.config, *data_type, *data)),
                },
            }
        }
    }

    fn string_of(&self, data_type: u8, data: u32) -> Option<String> {
        match data_type {
            TYPE_STRING => self.strings.get(data as usize).cloned(),
            TYPE_INT_DEC => Some((data as i32).to_string()),
            TYPE_INT_HEX => Some(format!("0x{data:x}")),
            TYPE_INT_BOOLEAN => Some(if data != 0 { "true".into() } else { "false".into() }),
            _ => None,
        }
    }

    /// Resolves a resource id to its default-configuration string value.
    pub fn resolve_string(&self, id: u32) -> Option<String> {
        let mut values = Vec::new();
        self.collect_values(id, 0, &mut values);
        // Prefer the default (no locale, no density) configuration; otherwise
        // prefer values without locale, then lowest density.
        values.sort_by_key(|(cfg, dtype, _)| {
            (
                if cfg.is_default() { 0 } else { 1 },
                if cfg.language == [0, 0] { 0 } else { 1 },
                if cfg.density == 0 { 0 } else { 1 },
                cfg.density,
                if *dtype == TYPE_STRING { 0 } else { 1 },
            )
        });
        for (_, dtype, data) in values {
            if let Some(s) = self.string_of(dtype, data) {
                if !s.is_empty() {
                    return Some(s);
                }
            }
        }
        None
    }

    /// Resolves an `@array/...` resource (complex bag entries) into its string
    /// items. Used for `xposedscope`, where each item is a package name.
    pub fn resolve_array(&self, id: u32) -> Vec<String> {
        let mut out = Vec::new();
        self.collect_array_items(id, 0, &mut out);
        out
    }

    fn collect_array_items(&self, id: u32, depth: u8, out: &mut Vec<String>) {
        if depth > 6 || out.len() > 2000 {
            return;
        }
        let pkg_id = (id >> 24) as u8;
        let type_id = ((id >> 16) & 0xff) as u8;
        let entry_idx = (id & 0xffff) as u16;
        let Some(pkg) = self.packages.get(&pkg_id) else { return };
        let Some(chunks) = pkg.types.get(&type_id) else { return };
        // Prefer the default configuration; fall back to the first chunk that
        // actually carries a complex bag for this entry.
        let mut chosen: Option<&Vec<BagItem>> = None;
        for chunk in chunks {
            if let Some(EntryValue::Complex(items)) = chunk.entries.get(&entry_idx) {
                if chosen.is_none() || chunk.config.is_default() {
                    chosen = Some(items);
                }
                if chunk.config.is_default() {
                    break;
                }
            }
        }
        let Some(items) = chosen else { return };
        for item in items {
            match item.data_type {
                TYPE_STRING => {
                    if let Some(s) = self.strings.get(item.data as usize) {
                        let s = s.trim();
                        if !s.is_empty() && !out.iter().any(|x| x == s) {
                            out.push(s.to_string());
                        }
                    }
                }
                TYPE_REFERENCE => {
                    if item.data != 0 {
                        let before = out.len();
                        self.collect_array_items(item.data, depth + 1, out);
                        if out.len() == before {
                            if let Some(s) = self.resolve_string(item.data) {
                                let s = s.trim();
                                if !s.is_empty() && !out.iter().any(|x| x == s) {
                                    out.push(s.to_string());
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// Collects all file-like string values for a resource id (used for
    /// icons). Returns `(density, path)` pairs; highest densities first.
    pub fn resolve_paths(&self, id: u32) -> Vec<(u16, String)> {
        let mut values = Vec::new();
        self.collect_values(id, 0, &mut values);
        let mut out: Vec<(u16, String)> = Vec::new();
        for (cfg, dtype, data) in values {
            if dtype != TYPE_STRING {
                continue;
            }
            let Some(s) = self.strings.get(data as usize) else {
                continue;
            };
            if s.starts_with("res/") && !s.ends_with(".xml") {
                match out.iter_mut().find(|(_, p)| p == s) {
                    Some((d, _)) => {
                        if cfg.density > *d {
                            *d = cfg.density;
                        }
                    }
                    None => out.push((cfg.density, s.clone())),
                }
            }
        }
        out.sort_by(|a, b| b.0.cmp(&a.0));
        out
    }

    /// Whether this table knows about a resource id at all.
    pub fn contains(&self, id: u32) -> bool {
        let pkg_id = (id >> 24) as u8;
        let type_id = ((id >> 16) & 0xff) as u8;
        let entry_idx = (id & 0xffff) as u16;
        self.packages
            .get(&pkg_id)
            .and_then(|p| p.types.get(&type_id))
            .map(|chunks| chunks.iter().any(|c| c.entries.contains_key(&entry_idx)))
            .unwrap_or(false)
    }
}

fn parse_type_chunk(data: &[u8], start: usize, size: usize) -> Option<(u8, TypeChunk)> {
    let header_size = u16_at(data, start + 2)? as usize;
    let end = start + size;
    let type_id = u8_at(data, start + 8)?;
    let flags = u8_at(data, start + 9)?;
    let entry_count = u32_at(data, start + 12)? as usize;
    let entries_start = u32_at(data, start + 16)? as usize;

    // ResTable_config begins at start + 20.
    let cfg_start = start + 20;
    let mut config = Config::default();
    if cfg_start + 12 <= end {
        config.language = [u8_at(data, cfg_start + 8).unwrap_or(0), u8_at(data, cfg_start + 9).unwrap_or(0)];
        config.country = [u8_at(data, cfg_start + 10).unwrap_or(0), u8_at(data, cfg_start + 11).unwrap_or(0)];
    }
    if cfg_start + 16 <= end {
        config.density = u16_at(data, cfg_start + 14).unwrap_or(0);
    }
    if cfg_start + 26 <= end {
        config.sdk_version = u16_at(data, cfg_start + 24).unwrap_or(0);
    }

    let offsets_at = start + header_size;
    let entries_base = start + entries_start;
    let mut entries = HashMap::new();
    // Guard against hostile counts.
    if entry_count > 1_500_000 || entries_base > end {
        return None;
    }

    if flags & FLAG_SPARSE != 0 {
        for i in 0..entry_count {
            let p = offsets_at + i * 4;
            let Some(idx) = u16_at(data, p) else { break };
            let Some(off4) = u16_at(data, p + 2) else { break };
            if let Some(v) = parse_entry(data, entries_base + off4 as usize * 4, end) {
                entries.insert(idx, v);
            }
        }
    } else if flags & FLAG_OFFSET16 != 0 {
        for i in 0..entry_count {
            let p = offsets_at + i * 2;
            let Some(v) = u16_at(data, p) else { break };
            if v == 0xffff {
                continue;
            }
            if let Some(val) = parse_entry(data, entries_base + v as usize * 4, end) {
                entries.insert(i as u16, val);
            }
        }
    } else {
        for i in 0..entry_count {
            let p = offsets_at + i * 4;
            let Some(v) = u32_at(data, p) else { break };
            if v == 0xffff_ffff {
                continue;
            }
            if let Some(val) = parse_entry(data, entries_base + v as usize, end) {
                entries.insert(i as u16, val);
            }
        }
    }

    Some((type_id, TypeChunk { config, entries }))
}

fn parse_entry(data: &[u8], at: usize, end: usize) -> Option<EntryValue> {
    if at + 8 > end {
        return None;
    }
    let flags = u16_at(data, at + 2)?;
    if flags & ENTRY_FLAG_COMPACT != 0 {
        // Compact entry: key u16, flags u16 (dataType in high byte), data u32.
        let data_type = (flags >> 8) as u8;
        let data_val = u32_at(data, at + 4)?;
        return Some(EntryValue::Simple { data_type, data: data_val });
    }
    let entry_size = u16_at(data, at)? as usize;
    if flags & ENTRY_FLAG_COMPLEX != 0 {
        // ResTable_map_entry: entry header (8) + parent (4) + count (4), then
        // `count` ResTable_map records (name u32 + Res_value 8 bytes each).
        let count = u32_at(data, at + 12)? as usize;
        let maps_at = at + entry_size.max(16);
        if count > 100_000 || maps_at.saturating_add(count.saturating_mul(12)) > end {
            return Some(EntryValue::Complex(Vec::new()));
        }
        let mut items = Vec::with_capacity(count);
        for i in 0..count {
            let m = maps_at + i * 12;
            let name = u32_at(data, m)?;
            let data_type = u8_at(data, m + 7)?;
            let data_val = u32_at(data, m + 8)?;
            items.push(BagItem { name, data_type, data: data_val });
        }
        return Some(EntryValue::Complex(items));
    }
    let value_at = at + entry_size.max(8);
    if value_at + 8 > end {
        return None;
    }
    // Res_value: size u16, res0 u8, dataType u8, data u32.
    let data_type = u8_at(data, value_at + 3)?;
    let data_val = u32_at(data, value_at + 4)?;
    Some(EntryValue::Simple { data_type, data: data_val })
}
