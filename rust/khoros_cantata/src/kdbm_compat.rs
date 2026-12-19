use crate::error::{CantataError, Result};
use byteorder::{BigEndian, ByteOrder, LittleEndian};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub const MAGIC: i32 = 0x13579ACF;
pub const OLD_MAGIC: i32 = 0x13579ACE;
pub const BUCKET_AVAIL: usize = 6;
pub const SMALL: usize = 4;
pub const BUCKET_ELEMS: usize = 48;

pub const KBIT: i32 = 1;
pub const KBYTE: i32 = 2;
pub const KUBYTE: i32 = 4;
pub const KSHORT: i32 = 8;
pub const KUSHORT: i32 = 16;
pub const KINT: i32 = 32;
pub const KUINT: i32 = 64;
pub const KLONG: i32 = 128;
pub const KULONG: i32 = 256;
pub const KFLOAT: i32 = 512;
pub const KDOUBLE: i32 = 1024;
pub const KCOMPLEX: i32 = 2048;
pub const KDCOMPLEX: i32 = 4096;
pub const KSTRING: i32 = 8192;
pub const KLOGICAL: i32 = 65536;

#[derive(Clone, Debug)]
pub struct KdbmHeader {
    pub machine_code: u8,
    pub little_endian: bool,
    pub long_size: usize,
    pub header_magic: i32,
    pub block_size: i32,
    pub dir_size: i32,
    pub dir_bits: i32,
    pub bucket_size: i32,
    pub bucket_elems: i32,
    pub next_block: i64,
    pub dir: i64,
}

#[derive(Clone, Debug)]
pub struct KdbmEntry {
    pub key: Vec<u8>,
    pub data: Vec<u8>,
    pub hash_value: i32,
    pub bucket_address: i64,
    pub slot: usize,
}

#[derive(Clone, Debug)]
pub struct Kdbm {
    pub path: Option<PathBuf>,
    pub data: Vec<u8>,
    pub header: KdbmHeader,
    pub directory: Vec<i64>,
    entries_cache: Option<Vec<KdbmEntry>>,
}

pub fn machine_little(code: u8) -> bool {
    matches!(code, 1 | 2 | 20 | 23)
}

pub fn machine_long_size(code: u8) -> usize {
    if code == 23 {
        8
    } else {
        4
    }
}

pub fn khash(key: &[u8]) -> i32 {
    let mut value = (0x238F13AFu32.wrapping_mul(key.len() as u32)) & 0x7FFFFFFF;
    for (i, ch) in key.iter().enumerate() {
        value = (value + ((*ch as u32) << ((i * 5) % 24))) & 0x7FFFFFFF;
    }
    ((1103515243u32.wrapping_mul(value).wrapping_add(12345)) & 0x7FFFFFFF) as i32
}

fn read_i32(data: &[u8], off: usize, le: bool) -> Result<i32> {
    if off + 4 > data.len() {
        return Err(CantataError::Kdbm("truncated i32".into()));
    }
    Ok(if le {
        LittleEndian::read_i32(&data[off..])
    } else {
        BigEndian::read_i32(&data[off..])
    })
}

fn read_long(data: &[u8], off: usize, le: bool, ls: usize) -> Result<i64> {
    if off + ls > data.len() {
        return Err(CantataError::Kdbm("truncated long".into()));
    }
    Ok(if ls == 8 {
        if le {
            LittleEndian::read_i64(&data[off..])
        } else {
            BigEndian::read_i64(&data[off..])
        }
    } else if le {
        LittleEndian::read_i32(&data[off..]) as i64
    } else {
        BigEndian::read_i32(&data[off..]) as i64
    })
}

fn write_i32(buf: &mut [u8], off: usize, v: i32, le: bool) {
    if le {
        LittleEndian::write_i32(&mut buf[off..], v);
    } else {
        BigEndian::write_i32(&mut buf[off..], v);
    }
}

fn write_long(buf: &mut [u8], off: usize, v: i64, le: bool, ls: usize) {
    if ls == 8 {
        if le {
            LittleEndian::write_i64(&mut buf[off..], v);
        } else {
            BigEndian::write_i64(&mut buf[off..], v);
        }
    } else if le {
        LittleEndian::write_i32(&mut buf[off..], v as i32);
    } else {
        BigEndian::write_i32(&mut buf[off..], v as i32);
    }
}

impl Kdbm {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let data = std::fs::read(path)?;
        Self::from_bytes(Some(path.to_path_buf()), data)
    }

    pub fn from_bytes(path: Option<PathBuf>, data: Vec<u8>) -> Result<Self> {
        if data.len() < 64 {
            return Err(CantataError::Kdbm("file too small for KDBM".into()));
        }
        let mut db = Self {
            path,
            data,
            header: KdbmHeader {
                machine_code: 0,
                little_endian: false,
                long_size: 4,
                header_magic: 0,
                block_size: 0,
                dir_size: 0,
                dir_bits: 0,
                bucket_size: 0,
                bucket_elems: 0,
                next_block: 0,
                dir: 0,
            },
            directory: Vec::new(),
            entries_cache: None,
        };
        db.header = db.read_header()?;
        db.directory = db.read_directory()?;
        Ok(db)
    }

    fn read_header(&self) -> Result<KdbmHeader> {
        let code = self.data[0];
        let le = machine_little(code);
        let magic = read_i32(&self.data, 1, le)?;
        if magic == OLD_MAGIC {
            return Err(CantataError::Kdbm("pre-Khoros-2.0 KDBM".into()));
        }
        if magic != MAGIC {
            return Err(CantataError::Kdbm(format!("bad KDBM magic 0x{magic:08x}")));
        }
        let block = read_i32(&self.data, 5, le)?;
        let ds = read_i32(&self.data, 9, le)?;
        let dbits = read_i32(&self.data, 13, le)?;
        let bs = read_i32(&self.data, 17, le)?;
        let be = read_i32(&self.data, 21, le)?;
        let ls = machine_long_size(code);
        let mut off = 1 + 6 * 4;
        let next_block = read_long(&self.data, off, le, ls)?;
        off += ls;
        let dir = read_long(&self.data, off, le, ls)?;
        Ok(KdbmHeader {
            machine_code: code,
            little_endian: le,
            long_size: ls,
            header_magic: magic,
            block_size: block,
            dir_size: ds,
            dir_bits: dbits,
            bucket_size: bs,
            bucket_elems: be,
            next_block,
            dir,
        })
    }

    fn read_directory(&self) -> Result<Vec<i64>> {
        let h = &self.header;
        let n = (h.dir_size as usize) / h.long_size;
        if h.dir < 0 || (h.dir as usize) + n * h.long_size > self.data.len() {
            return Err(CantataError::Kdbm("directory outside file".into()));
        }
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            out.push(read_long(&self.data, h.dir as usize + i * h.long_size, h.little_endian, h.long_size)?);
        }
        Ok(out)
    }

    fn bucket(&self, addr: i64) -> Result<(i32, i32, Vec<(i32, i32, i32, i64, Vec<u8>)>)> {
        let h = &self.header;
        let mut p = addr as usize;
        if addr < 0 || p + h.bucket_size as usize > self.data.len() {
            return Err(CantataError::Kdbm("bucket outside file".into()));
        }
        let _av = read_i32(&self.data, p, h.little_endian)?;
        let bits = read_i32(&self.data, p + 4, h.little_endian)?;
        let count = read_i32(&self.data, p + 8, h.little_endian)?;
        p += 12;
        p += BUCKET_AVAIL * 2 * h.long_size;
        let mut rows = Vec::new();
        for _ in 0..h.bucket_elems {
            let hv = read_i32(&self.data, p, h.little_endian)?;
            let ks = read_i32(&self.data, p + 4, h.little_endian)?;
            let ds = read_i32(&self.data, p + 8, h.little_endian)?;
            p += 12;
            let ptr = read_long(&self.data, p, h.little_endian, h.long_size)?;
            p += h.long_size;
            let key_start = self.data[p..p + SMALL].to_vec();
            p += SMALL;
            rows.push((hv, ks, ds, ptr, key_start));
        }
        Ok((bits, count, rows))
    }

    pub fn entries(&mut self) -> Result<Vec<KdbmEntry>> {
        if let Some(e) = &self.entries_cache {
            return Ok(e.clone());
        }
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for &addr in &self.directory {
            if !seen.insert(addr) {
                continue;
            }
            let (_bits, _count, rows) = self.bucket(addr)?;
            for (slot, (hv, ks, ds, ptr, _)) in rows.into_iter().enumerate() {
                if hv == -1 {
                    continue;
                }
                if ptr < 0 || (ptr as usize) + (ks as usize) + (ds as usize) > self.data.len() {
                    return Err(CantataError::Kdbm("entry outside file".into()));
                }
                let p = ptr as usize;
                let key = self.data[p..p + ks as usize].to_vec();
                let val = self.data[p + ks as usize..p + ks as usize + ds as usize].to_vec();
                out.push(KdbmEntry {
                    key,
                    data: val,
                    hash_value: hv,
                    bucket_address: addr,
                    slot,
                });
            }
        }
        self.entries_cache = Some(out.clone());
        Ok(out)
    }

    pub fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        let hv = khash(key);
        let h = &self.header;
        let di = (hv as u32 >> (31 - h.dir_bits)) as usize;
        if di >= self.directory.len() {
            return Ok(None);
        }
        let addr = self.directory[di];
        let (_b, _c, rows) = self.bucket(addr)?;
        let mut loc = (hv as usize) % (h.bucket_elems as usize);
        let start = loc;
        while rows[loc].0 != -1 {
            let (rh, ks, ds, ptr, _) = &rows[loc];
            if *rh == hv && *ks as usize == key.len() && self.data[*ptr as usize..*ptr as usize + key.len()] == *key {
                let p = *ptr as usize + key.len();
                return Ok(Some(self.data[p..p + *ds as usize].to_vec()));
            }
            loc = (loc + 1) % (h.bucket_elems as usize);
            if loc == start {
                break;
            }
        }
        Ok(None)
    }

    pub fn get_str(&self, key: &str) -> Result<Option<Vec<u8>>> {
        let mut k = key.as_bytes().to_vec();
        k.push(0);
        self.get(&k)
    }

    pub fn as_dict(&mut self) -> Result<HashMap<String, Vec<u8>>> {
        let mut m = HashMap::new();
        for e in self.entries()? {
            let key = String::from_utf8_lossy(e.key.strip_suffix(&[0]).unwrap_or(&e.key)).to_string();
            m.insert(key, e.data);
        }
        Ok(m)
    }

    pub fn write_records(path: impl AsRef<Path>, records: Vec<(Vec<u8>, Vec<u8>)>, machine_code: u8) -> Result<Self> {
        let path = path.as_ref();
        let le = machine_little(machine_code);
        let ls = machine_long_size(machine_code);
        let block_size: usize = if ls == 8 { 2048 } else { 1024 };
        let mut norm = Vec::new();
        let mut seen = HashSet::new();
        for (key, val) in records {
            if !seen.insert(key.clone()) {
                return Err(CantataError::Kdbm(format!("duplicate KDBM key {key:?}")));
            }
            let hv = khash(&key);
            norm.push((key, val, hv));
        }
        let mut dir_size = 8 * ls;
        let mut dir_bits = 3i32;
        while dir_size < block_size {
            dir_size *= 2;
            dir_bits += 1;
        }
        let bucket_elems = 48usize;
        let mut buckets: HashMap<usize, Vec<(Vec<u8>, Vec<u8>, i32)>> = HashMap::new();
        buckets.insert(0, norm);
        let mut depths: HashMap<usize, i32> = HashMap::new();
        depths.insert(0, 0);
        let mut next_bid = 1usize;
        loop {
            let target = buckets.iter().find(|(_, items)| items.len() > bucket_elems).map(|(k, _)| *k);
            let Some(target) = target else { break };
            let depth = depths[&target];
            if depth >= dir_bits {
                return Err(CantataError::Kdbm("unable to split KDBM bucket at directory depth".into()));
            }
            let items = buckets.remove(&target).unwrap();
            depths.remove(&target);
            let nd = depth + 1;
            let bitpos = 30 - depth;
            let mut b0 = Vec::new();
            let mut b1 = Vec::new();
            for rec in items {
                if ((rec.2 as u32) >> bitpos) & 1 == 1 {
                    b1.push(rec);
                } else {
                    b0.push(rec);
                }
            }
            buckets.insert(target, b0);
            buckets.insert(next_bid, b1);
            depths.insert(target, nd);
            depths.insert(next_bid, nd);
            next_bid += 1;
        }
        let mut bucket_items: Vec<(usize, Vec<(Vec<u8>, Vec<u8>, i32)>)> = buckets.into_iter().collect();
        bucket_items.sort_by_key(|(bid, _)| *bid);
        let mut bucket_addr = HashMap::new();
        for (i, (bid, _)) in bucket_items.iter().enumerate() {
            bucket_addr.insert(*bid, ((2 + i) * block_size) as i64);
        }
        let mut directory = Vec::new();
        for di in 0..(dir_size / ls) {
            let mut chosen = None;
            for (bid, items) in &bucket_items {
                let d = depths[bid];
                if d == 0 {
                    chosen = Some(*bid);
                    break;
                }
                let prefix = di >> (dir_bits - d);
                let hp = if items.is_empty() {
                    None
                } else {
                    Some((items[0].2 as u32 >> (31 - d)) as usize)
                };
                if hp == Some(prefix) {
                    chosen = Some(*bid);
                    break;
                }
            }
            let bid = chosen.ok_or_else(|| CantataError::Kdbm("internal directory construction error".into()))?;
            directory.push(bucket_addr[&bid]);
        }
        let bucket_count = bucket_items.len();
        let data_start = (2 + bucket_count) * block_size;
        let mut blob = vec![0u8; data_start];
        blob[0] = machine_code;
        write_i32(&mut blob, 1, MAGIC, le);
        write_i32(&mut blob, 5, block_size as i32, le);
        write_i32(&mut blob, 9, dir_size as i32, le);
        write_i32(&mut blob, 13, dir_bits, le);
        write_i32(&mut blob, 17, block_size as i32, le);
        write_i32(&mut blob, 21, bucket_elems as i32, le);
        write_long(&mut blob, 1 + 6 * 4, 0, le, ls);
        write_long(&mut blob, 1 + 6 * 4 + ls, block_size as i64, le, ls);
        write_i32(&mut blob, 1 + 6 * 4 + 2 * ls, 122, le);
        write_i32(&mut blob, 1 + 6 * 4 + 2 * ls + 4, 0, le);
        write_long(&mut blob, 1 + 6 * 4 + 2 * ls + 8, 0, le, ls);
        write_long(&mut blob, 1 + 6 * 4 + 3 * ls + 8, 0, le, ls);
        let mut off = block_size;
        for (i, addr) in directory.iter().enumerate() {
            write_long(&mut blob, off + i * ls, *addr, le, ls);
        }
        let mut next_ptr = data_start;
        let row_size = 12 + ls + SMALL;
        let bucket_prefix = 12 + BUCKET_AVAIL * 2 * ls;
        for (bid, items) in &bucket_items {
            let addr = bucket_addr[bid] as usize;
            let mut bucket = vec![0u8; block_size];
            write_i32(&mut bucket, 0, 0, le);
            write_i32(&mut bucket, 4, depths[bid], le);
            write_i32(&mut bucket, 8, items.len() as i32, le);
            for i in 0..bucket_elems {
                let q = bucket_prefix + i * row_size;
                write_i32(&mut bucket, q, -1, le);
                write_i32(&mut bucket, q + 4, 0, le);
                write_i32(&mut bucket, q + 8, 0, le);
                write_long(&mut bucket, q + 12, 0, le, ls);
            }
            let mut used = HashSet::new();
            for (key, val, hv) in items {
                let mut slot = (*hv as usize) % bucket_elems;
                let start = slot;
                while used.contains(&slot) {
                    slot = (slot + 1) % bucket_elems;
                    if slot == start {
                        return Err(CantataError::Kdbm("KDBM bucket overflow".into()));
                    }
                }
                used.insert(slot);
                let ptr = next_ptr as i64;
                blob.extend_from_slice(key);
                blob.extend_from_slice(val);
                next_ptr += key.len() + val.len();
                let q = bucket_prefix + slot * row_size;
                write_i32(&mut bucket, q, *hv, le);
                write_i32(&mut bucket, q + 4, key.len() as i32, le);
                write_i32(&mut bucket, q + 8, val.len() as i32, le);
                write_long(&mut bucket, q + 12, ptr, le, ls);
                let mut ks = [0u8; 4];
                for i in 0..key.len().min(4) {
                    ks[i] = key[i];
                }
                bucket[q + 12 + ls..q + 12 + ls + SMALL].copy_from_slice(&ks);
            }
            blob[addr..addr + block_size].copy_from_slice(&bucket);
        }
        write_long(&mut blob, 1 + 6 * 4, next_ptr as i64, le, ls);
        std::fs::write(path, &blob)?;
        Self::open(path)
    }
}

pub fn encode_typed_i32(values: &[i32], le: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(values.len() * 4);
    for v in values {
        let mut b = [0u8; 4];
        if le {
            LittleEndian::write_i32(&mut b, *v);
        } else {
            BigEndian::write_i32(&mut b, *v);
        }
        out.extend_from_slice(&b);
    }
    out
}

pub fn encode_typed_f64(values: &[f64], le: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(values.len() * 8);
    for v in values {
        let mut b = [0u8; 8];
        if le {
            LittleEndian::write_f64(&mut b, *v);
        } else {
            BigEndian::write_f64(&mut b, *v);
        }
        out.extend_from_slice(&b);
    }
    out
}

pub fn encode_typed_strings(values: &[&str]) -> Vec<u8> {
    let mut out = Vec::new();
    for s in values {
        out.extend_from_slice(s.as_bytes());
        out.push(0);
    }
    out
}

pub fn decode_typed_i32(payload: &[u8], count: usize, le: bool) -> Vec<i32> {
    (0..count)
        .map(|i| {
            if le {
                LittleEndian::read_i32(&payload[i * 4..])
            } else {
                BigEndian::read_i32(&payload[i * 4..])
            }
        })
        .collect()
}

pub fn decode_typed_f64(payload: &[u8], count: usize, le: bool) -> Vec<f64> {
    (0..count)
        .map(|i| {
            if le {
                LittleEndian::read_f64(&payload[i * 8..])
            } else {
                BigEndian::read_f64(&payload[i * 8..])
            }
        })
        .collect()
}

pub fn decode_typed_strings(payload: &[u8], count: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut p = 0;
    for _ in 0..count {
        let q = payload[p..].iter().position(|b| *b == 0).map(|i| p + i).unwrap_or(payload.len());
        out.push(String::from_utf8_lossy(&payload[p..q]).to_string());
        p = q + 1;
        if p > payload.len() {
            break;
        }
    }
    out
}

pub fn typed_record(num: i32, size: i32, dtype: i32, payload: &[u8], le: bool) -> Vec<u8> {
    let mut out = vec![0u8; 12];
    write_i32(&mut out, 0, num, le);
    write_i32(&mut out, 4, size, le);
    write_i32(&mut out, 8, dtype, le);
    out.extend_from_slice(payload);
    out
}

pub fn parse_typed_header(raw: &[u8], le: bool) -> Result<(i32, i32, i32)> {
    if raw.len() < 12 {
        return Err(CantataError::Viff("VIFF record shorter than typed header".into()));
    }
    Ok((read_i32(raw, 0, le)?, read_i32(raw, 4, le)?, read_i32(raw, 8, le)?))
}

pub fn nul_key(s: &str) -> Vec<u8> {
    let mut k = s.as_bytes().to_vec();
    k.push(0);
    k
}
