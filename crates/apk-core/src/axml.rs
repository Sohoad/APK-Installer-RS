//! Minimal, dependency-free reader for Android binary XML (AXML) used by
//! `AndroidManifest.xml`. Only the pieces needed to read a manifest are kept,
//! but unknown chunks are skipped safely so newer manifests still parse.

pub const RES_STRING_POOL_TYPE: u16 = 0x0001;
pub const RES_XML_TYPE: u16 = 0x0003;
pub const RES_XML_START_NAMESPACE_TYPE: u16 = 0x0100;
pub const RES_XML_END_NAMESPACE_TYPE: u16 = 0x0101;
pub const RES_XML_START_ELEMENT_TYPE: u16 = 0x0102;
pub const RES_XML_END_ELEMENT_TYPE: u16 = 0x0103;
pub const RES_XML_CDATA_TYPE: u16 = 0x0104;
pub const RES_XML_RESOURCE_MAP_TYPE: u16 = 0x0180;

pub const TYPE_NULL: u8 = 0x00;
pub const TYPE_REFERENCE: u8 = 0x01;
pub const TYPE_ATTRIBUTE: u8 = 0x02;
pub const TYPE_STRING: u8 = 0x03;
pub const TYPE_FLOAT: u8 = 0x04;
pub const TYPE_DIMENSION: u8 = 0x05;
pub const TYPE_FRACTION: u8 = 0x06;
pub const TYPE_INT_DEC: u8 = 0x10;
pub const TYPE_INT_HEX: u8 = 0x11;
pub const TYPE_INT_BOOLEAN: u8 = 0x12;

#[inline]
fn u16_at(data: &[u8], off: usize) -> Result<u16, String> {
    data.get(off..off + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .ok_or_else(|| "AXML 读取越界 (u16)".to_string())
}

#[inline]
fn u32_at(data: &[u8], off: usize) -> Result<u32, String> {
    data.get(off..off + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| "AXML 读取越界 (u32)".to_string())
}

#[derive(Debug, Clone, Default)]
pub struct StringPool {
    strings: Vec<String>,
}

impl StringPool {
    pub fn get(&self, index: u32) -> Option<&str> {
        self.strings.get(index as usize).map(|s| s.as_str())
    }

    pub fn strings(&self) -> &[String] {
        &self.strings
    }

    fn read_len_utf8(data: &[u8], pos: &mut usize) -> Result<usize, String> {
        let b0 = *data.get(*pos).ok_or("字符串长度越界")?;
        *pos += 1;
        if b0 & 0x80 != 0 {
            let b1 = *data.get(*pos).ok_or("字符串长度越界")?;
            *pos += 1;
            Ok((((b0 & 0x7f) as usize) << 8) | b1 as usize)
        } else {
            Ok(b0 as usize)
        }
    }

    fn read_len_utf16(data: &[u8], pos: &mut usize) -> Result<usize, String> {
        let v = u16_at(data, *pos)?;
        *pos += 2;
        if v & 0x8000 != 0 {
            let v2 = u16_at(data, *pos)?;
            *pos += 2;
            Ok((((v & 0x7fff) as usize) << 16) | v2 as usize)
        } else {
            Ok(v as usize)
        }
    }

    /// Parses a `ResStringPool` chunk starting at `start` inside `data`.
    /// Returns the pool and the total chunk size in bytes.
    pub fn parse(data: &[u8], start: usize) -> Result<(Self, usize), String> {
        let ctype = u16_at(data, start)?;
        if ctype != RES_STRING_POOL_TYPE {
            return Err(format!("不是字符串池 chunk: 0x{ctype:04x}"));
        }
        let header_size = u16_at(data, start + 2)? as usize;
        let chunk_size = u32_at(data, start + 4)? as usize;
        if chunk_size < 8 || start + chunk_size > data.len() {
            return Err("字符串池 chunk 大小非法".into());
        }
        let string_count = u32_at(data, start + 8)? as usize;
        let flags = u32_at(data, start + 16)?;
        let strings_start = u32_at(data, start + 20)? as usize;
        let utf8 = flags & 0x100 != 0;
        let offsets_start = start + header_size;
        let mut strings = Vec::with_capacity(string_count.min(1 << 20));

        for i in 0..string_count {
            let off = u32_at(data, offsets_start + i * 4)? as usize;
            let mut pos = start + strings_start + off;
            if pos >= start + chunk_size {
                strings.push(String::new());
                continue;
            }
            if utf8 {
                let _utf16_len = Self::read_len_utf8(data, &mut pos)?;
                let byte_len = Self::read_len_utf8(data, &mut pos)?;
                let bytes = data.get(pos..pos + byte_len).unwrap_or(&[]);
                strings.push(String::from_utf8_lossy(bytes).into_owned());
            } else {
                let char_len = Self::read_len_utf16(data, &mut pos)?;
                let bytes = data.get(pos..pos + char_len * 2).unwrap_or(&[]);
                let units: Vec<u16> = bytes
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                strings.push(String::from_utf16_lossy(&units));
            }
        }
        Ok((Self { strings }, chunk_size))
    }
}

#[derive(Debug, Clone)]
pub struct XmlAttr {
    pub namespace: Option<String>,
    pub name: String,
    pub raw: Option<String>,
    pub data_type: u8,
    pub data: u32,
}

#[derive(Debug, Clone, Default)]
pub struct XmlElement {
    pub name: String,
    pub attrs: Vec<XmlAttr>,
    pub children: Vec<XmlElement>,
}

impl XmlElement {
    pub fn attr(&self, name: &str) -> Option<&XmlAttr> {
        self.attrs.iter().find(|a| a.name == name)
    }

    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a XmlElement> {
        self.children.iter().filter(move |c| c.name == name)
    }

    pub fn child(&self, name: &str) -> Option<&XmlElement> {
        self.children.iter().find(|c| c.name == name)
    }
}

#[derive(Debug, Clone)]
pub struct XmlDocument {
    pub pool: StringPool,
    pub root: XmlElement,
}

impl XmlAttr {
    /// Best-effort string rendering of an attribute value. `raw` preserves the
    /// literal text aapt wrote for plain strings.
    pub fn as_string(&self, pool: &StringPool) -> Option<String> {
        if matches!(self.data_type, TYPE_STRING) {
            if let Some(s) = pool.get(self.data) {
                return Some(s.to_string());
            }
        }
        if let Some(raw) = &self.raw {
            if !raw.is_empty() {
                return Some(raw.clone());
            }
        }
        match self.data_type {
            TYPE_INT_BOOLEAN => Some(if self.data != 0 { "true".into() } else { "false".into() }),
            TYPE_INT_DEC => Some((self.data as i32).to_string()),
            TYPE_INT_HEX => Some(format!("0x{:x}", self.data)),
            TYPE_REFERENCE => Some(format!("@0x{:08x}", self.data)),
            TYPE_FLOAT => Some(f32::from_bits(self.data).to_string()),
            _ => None,
        }
    }

    pub fn as_u64(&self, pool: &StringPool) -> Option<u64> {
        match self.data_type {
            TYPE_INT_DEC | TYPE_INT_HEX => Some(self.data as u64),
            TYPE_INT_BOOLEAN => Some(if self.data != 0 { 1 } else { 0 }),
            TYPE_STRING => pool.get(self.data).and_then(|s| s.trim().parse::<u64>().ok()),
            _ => self.raw.as_deref().and_then(|s| s.trim().parse::<u64>().ok()),
        }
    }

    pub fn as_reference(&self) -> Option<u32> {
        if self.data_type == TYPE_REFERENCE && self.data != 0 {
            Some(self.data)
        } else {
            None
        }
    }
}

/// Parses the whole AXML document.
pub fn parse_axml(data: &[u8]) -> Result<XmlDocument, String> {
    let top_type = u16_at(data, 0)?;
    if top_type != RES_XML_TYPE {
        return Err(format!("AndroidManifest 不是二进制 XML（chunk=0x{top_type:04x}）"));
    }
    let header_size = u16_at(data, 2)? as usize;
    let total_size = u32_at(data, 4)? as usize;
    let end = total_size.min(data.len());
    let mut pos = header_size.max(8);

    let mut pool = StringPool::default();
    let mut _res_map: Vec<u32> = Vec::new();
    let mut stack: Vec<XmlElement> = Vec::new();
    let mut root: Option<XmlElement> = None;

    while pos + 8 <= end {
        let ctype = u16_at(data, pos)?;
        let hsize = u16_at(data, pos + 2)? as usize;
        let csize = u32_at(data, pos + 4)? as usize;
        if csize < 8 || pos + csize > end {
            break;
        }
        match ctype {
            RES_STRING_POOL_TYPE => {
                if let Ok((p, _)) = StringPool::parse(data, pos) {
                    if pool.strings.is_empty() {
                        pool = p;
                    }
                }
            }
            RES_XML_RESOURCE_MAP_TYPE => {
                let count = csize.saturating_sub(hsize) / 4;
                _res_map.clear();
                for i in 0..count {
                    if let Ok(v) = u32_at(data, pos + hsize + i * 4) {
                        _res_map.push(v);
                    }
                }
            }
            RES_XML_START_ELEMENT_TYPE => {
                if let Some(el) = parse_start_element(data, pos, csize, &pool) {
                    stack.push(el);
                }
            }
            RES_XML_END_ELEMENT_TYPE => {
                if let Some(el) = stack.pop() {
                    if let Some(parent) = stack.last_mut() {
                        parent.children.push(el);
                    } else if root.is_none() {
                        root = Some(el);
                    }
                }
            }
            _ => {}
        }
        pos += csize;
    }

    match root {
        Some(root) => Ok(XmlDocument { pool, root }),
        None => Err("AndroidManifest 中没有可解析的根元素".into()),
    }
}

fn parse_start_element(data: &[u8], chunk: usize, csize: usize, pool: &StringPool) -> Option<XmlElement> {
    // ResXMLTree_node: header(8) + lineNumber(4) + comment(4)
    // ResXMLTree_attrExt: ns(4) + name(4) + attributeStart(2) + attributeSize(2)
    //                    + attributeCount(2) + idIndex(2) + classIndex(2) + styleIndex(2)
    let name_idx = u32_at(data, chunk + 20).ok()?;
    let name = pool.get(name_idx)?.to_string();
    let attr_start = u16_at(data, chunk + 24).ok()? as usize;
    let attr_size = u16_at(data, chunk + 26).ok()? as usize;
    let attr_count = u16_at(data, chunk + 28).ok()? as usize;
    let stride = attr_size.max(20);
    let mut attrs = Vec::with_capacity(attr_count.min(256));

    for i in 0..attr_count {
        let a = chunk + 16 + attr_start + i * stride;
        if a + 20 > chunk + csize || a + 20 > data.len() {
            break;
        }
        let ns_idx = u32_at(data, a).ok()?;
        let attr_name_idx = u32_at(data, a + 4).ok()?;
        let raw_idx = u32_at(data, a + 8).ok()?;
        let data_type = *data.get(a + 15)?;
        let value = u32_at(data, a + 16).ok()?;
        let Some(attr_name) = pool.get(attr_name_idx) else {
            continue;
        };
        let namespace = if ns_idx == u32::MAX {
            None
        } else {
            pool.get(ns_idx).map(|s| s.to_string())
        };
        let raw = if raw_idx == u32::MAX {
            None
        } else {
            pool.get(raw_idx).map(|s| s.to_string())
        };
        attrs.push(XmlAttr {
            namespace,
            name: attr_name.to_string(),
            raw,
            data_type,
            data: value,
        });
    }

    Some(XmlElement {
        name,
        attrs,
        children: Vec::new(),
    })
}

/// Decodes a binary resource string referenced by index.
pub fn pool_string(pool: &StringPool, index: u32) -> Option<&str> {
    pool.get(index)
}
