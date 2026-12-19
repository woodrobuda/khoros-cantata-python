use crate::error::Result;
use crate::kdbm_compat::{nul_key, Kdbm};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct SoftwareObject {
    pub name: String,
    pub object_type: String,
    pub attributes: HashMap<String, String>,
}

#[derive(Clone, Debug)]
pub struct Toolbox {
    pub name: String,
    pub attributes: HashMap<String, String>,
    pub software_objects: Vec<SoftwareObject>,
}

impl Toolbox {
    pub fn object(&self, name: &str) -> Option<&SoftwareObject> {
        self.software_objects.iter().find(|o| o.name == name)
    }
}

fn decode(raw: &[u8]) -> String {
    let trimmed = raw.strip_suffix(&[0]).unwrap_or(raw);
    String::from_utf8_lossy(trimmed).to_string()
}

pub fn read_cms(path: impl AsRef<Path>) -> Result<HashMap<String, String>> {
    let mut db = Kdbm::open(path)?;
    let mut attrs = HashMap::new();
    for e in db.entries()? {
        let key = decode(&e.key);
        attrs.insert(key, decode(&e.data));
    }
    Ok(attrs)
}

pub fn read_toolbox_db(path: impl AsRef<Path>, name: Option<&str>) -> Result<Toolbox> {
    let attrs = read_cms(path)?;
    let tb_name = name
        .map(|s| s.to_string())
        .unwrap_or_else(|| attrs.get("TB_NAME").cloned().unwrap_or_default());
    let mut tb = Toolbox {
        name: tb_name,
        attributes: attrs.clone(),
        software_objects: Vec::new(),
    };
    if let Some(raw) = attrs.get("SOFTWARE_OBJECTS") {
        for line in raw.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if let Some((oname, otype)) = line.split_once(':') {
                tb.software_objects.push(SoftwareObject {
                    name: oname.to_string(),
                    object_type: otype.to_string(),
                    attributes: HashMap::new(),
                });
            } else {
                tb.software_objects.push(SoftwareObject {
                    name: line.to_string(),
                    object_type: String::new(),
                    attributes: HashMap::new(),
                });
            }
        }
    }
    Ok(tb)
}

pub fn write_cms(path: impl AsRef<Path>, attributes: &[(&str, &str)]) -> Result<Kdbm> {
    let records = attributes
        .iter()
        .map(|(k, v)| {
            let mut raw = v.as_bytes().to_vec();
            raw.push(0);
            (nul_key(k), raw)
        })
        .collect();
    Kdbm::write_records(path, records, 8)
}

pub fn prog_type(name: &str) -> Option<i32> {
    Some(match name {
        "kroutine" => 1,
        "xvroutine" => 2,
        "example" => 4,
        "xexample" => 8,
        "testsuite" => 16,
        "library" => 32,
        "script" => 64,
        "pane" => 128,
        "manual" => 256,
        "mindex" => 512,
        "mglossary" => 1024,
        "dir" => 2048,
        "mdir" => 4096,
        _ => return None,
    })
}
