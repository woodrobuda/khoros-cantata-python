use crate::error::{CantataError, Result};
use crate::kdbm_compat::*;
use byteorder::ByteOrder;
use std::collections::HashMap;
use std::path::Path;

pub const VERSION: &str = "2.0b";
pub const COOKIE: &str = "ThisIsAViff";

#[derive(Clone, Debug, Default)]
pub struct ViffSegment {
    pub name: String,
    pub attributes: HashMap<String, String>,
    pub data_f64: Option<Vec<f64>>,
    pub datatype: Option<i32>,
    pub size: Vec<usize>,
    pub dimension: usize,
    pub index_order: Vec<usize>,
}

#[derive(Clone, Debug)]
pub struct ViffObject {
    pub attributes: HashMap<String, String>,
    pub segments: HashMap<String, ViffSegment>,
    pub machine_code: u8,
    pub source_path: Option<String>,
}

impl Default for ViffObject {
    fn default() -> Self {
        Self {
            attributes: HashMap::new(),
            segments: HashMap::new(),
            machine_code: 8,
            source_path: None,
        }
    }
}

impl ViffObject {
    pub fn segment(&mut self, name: &str) -> &mut ViffSegment {
        self.segments.entry(name.to_string()).or_insert_with(|| ViffSegment {
            name: name.to_string(),
            ..Default::default()
        })
    }
    pub fn version(&self) -> Option<&str> {
        self.attributes.get("Version").map(|s| s.as_str())
    }
    pub fn cookie(&self) -> Option<&str> {
        self.attributes.get("ViffMagicCookie").map(|s| s.as_str())
    }
}

fn infer_type_f64() -> i32 {
    KDOUBLE
}

pub fn write_viff(path: impl AsRef<Path>, obj: &ViffObject) -> Result<()> {
    let le = machine_little(obj.machine_code);
    let mut records: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    records.push((nul_key("Version"), b"2.0b\0".to_vec()));
    records.push((nul_key("ViffMagicCookie"), b"ThisIsAViff\0".to_vec()));
    for (name, s) in &obj.segments {
        if let Some(data) = &s.data_f64 {
            records.push((nul_key(&format!("{name}:")), encode_typed_f64(data, le)));
        }
        let dim = if s.dimension > 0 {
            s.dimension
        } else {
            s.size.len()
        };
        let size = if s.size.is_empty() {
            vec![s.data_f64.as_ref().map(|d| d.len()).unwrap_or(0)]
        } else {
            s.size.clone()
        };
        let order = if s.index_order.is_empty() {
            (0..dim).collect()
        } else {
            s.index_order.clone()
        };
        if dim > 0 {
            let dtype = s.datatype.unwrap_or(infer_type_f64());
            records.push((
                nul_key(&format!("{name}:dimension")),
                typed_record(1, 1, KINT, &encode_typed_i32(&[dim as i32], le), le),
            ));
            records.push((
                nul_key(&format!("{name}:data_type")),
                typed_record(1, 1, KINT, &encode_typed_i32(&[dtype], le), le),
            ));
            let size_i: Vec<i32> = size.iter().map(|v| *v as i32).collect();
            records.push((
                nul_key(&format!("{name}:size")),
                typed_record(1, size_i.len() as i32, KINT, &encode_typed_i32(&size_i, le), le),
            ));
            let order_i: Vec<i32> = order.iter().map(|v| *v as i32).collect();
            records.push((
                nul_key(&format!("{name}:index_order")),
                typed_record(1, order_i.len() as i32, KINT, &encode_typed_i32(&order_i, le), le),
            ));
        }
    }
    Kdbm::write_records(path, records, obj.machine_code)?;
    Ok(())
}

pub fn read_viff(path: impl AsRef<Path>) -> Result<ViffObject> {
    let path = path.as_ref();
    let mut db = Kdbm::open(path)?;
    let version = db.get_str("Version")?.ok_or_else(|| CantataError::Viff("missing Version".into()))?;
    if version != b"2.0b\0" {
        return Err(CantataError::Viff("not a Khoros 2.0b VIFF version record".into()));
    }
    let cookie = db
        .get_str("ViffMagicCookie")?
        .ok_or_else(|| CantataError::Viff("missing cookie".into()))?;
    if cookie != b"ThisIsAViff\0" {
        return Err(CantataError::Viff("bad VIFF magic cookie".into()));
    }
    let mut obj = ViffObject {
        machine_code: db.header.machine_code,
        source_path: Some(path.display().to_string()),
        ..Default::default()
    };
    obj.attributes.insert("Version".into(), VERSION.into());
    obj.attributes.insert("ViffMagicCookie".into(), COOKIE.into());
    let le = db.header.little_endian;
    let mut pending: Vec<(String, Vec<u8>)> = Vec::new();
    for ent in db.entries()? {
        let key = String::from_utf8_lossy(ent.key.strip_suffix(&[0]).unwrap_or(&ent.key)).to_string();
        if key == "Version" || key == "ViffMagicCookie" {
            continue;
        }
        if let Some((segname, attr)) = key.split_once(':') {
            if segname.is_empty() {
                continue;
            }
            if attr.is_empty() {
                pending.push((segname.to_string(), ent.data));
            } else {
                let (num, size, dtype) = parse_typed_header(&ent.data, le)?;
                let payload = &ent.data[12..];
                let seg = obj.segment(segname);
                if attr == "dimension" {
                    let vals = decode_typed_i32(payload, (num * size) as usize, le);
                    seg.dimension = vals.first().copied().unwrap_or(0) as usize;
                } else if attr == "size" {
                    seg.size = decode_typed_i32(payload, (num * size) as usize, le)
                        .into_iter()
                        .map(|v| v as usize)
                        .collect();
                } else if attr == "index_order" {
                    seg.index_order = decode_typed_i32(payload, (num * size) as usize, le)
                        .into_iter()
                        .map(|v| v as usize)
                        .collect();
                } else if attr == "data_type" {
                    let vals = decode_typed_i32(payload, (num * size) as usize, le);
                    seg.datatype = vals.first().copied();
                } else {
                    let _ = dtype;
                    seg.attributes.insert(attr.to_string(), format!("{payload:?}"));
                }
            }
        }
    }
    for (name, raw) in pending {
        let seg = obj.segment(&name);
        let dtype = seg
            .datatype
            .ok_or_else(|| CantataError::Viff(format!("no data_type for VIFF segment {name}")))?;
        if dtype == KDOUBLE {
            let count = if raw.len() >= 8 { raw.len() / 8 } else { 0 };
            seg.data_f64 = Some(decode_typed_f64(&raw, count, le));
        } else if dtype == KFLOAT {
            // stored as f32
            let count = raw.len() / 4;
            let mut vals = Vec::new();
            for i in 0..count {
                let bits = if le {
                    byteorder::LittleEndian::read_f32(&raw[i * 4..])
                } else {
                    byteorder::BigEndian::read_f32(&raw[i * 4..])
                };
                vals.push(bits as f64);
            }
            seg.data_f64 = Some(vals);
        } else {
            return Err(CantataError::Viff(format!("unsupported dtype {dtype}")));
        }
    }
    Ok(obj)
}
