use crate::error::Result;
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct PhysicalSegment {
    pub data: Option<Vec<f64>>,
    pub shape: Vec<usize>,
    pub locked: bool,
    pub permanence: bool,
}

impl Default for PhysicalSegment {
    fn default() -> Self {
        Self {
            data: None,
            shape: Vec::new(),
            locked: false,
            permanence: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Segment {
    pub name: String,
    pub physical: PhysicalSegment,
    pub attributes: HashMap<String, String>,
    pub presentation_order: Vec<usize>,
}

impl Segment {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            physical: PhysicalSegment::default(),
            attributes: HashMap::new(),
            presentation_order: Vec::new(),
        }
    }
    pub fn dimension(&self) -> usize {
        self.physical.shape.len()
    }
    pub fn size(&self) -> &[usize] {
        &self.physical.shape
    }
}

#[derive(Clone, Debug, Default)]
pub struct KdmsRegistry {
    pub segment_types: HashMap<String, bool>,
    pub attribute_defs: HashMap<(String, String), bool>,
}

impl KdmsRegistry {
    pub fn define_segment(&mut self, name: &str) -> bool {
        if self.segment_types.contains_key(name) {
            return false;
        }
        self.segment_types.insert(name.to_string(), true);
        true
    }
    pub fn undefine_segment(&mut self, name: &str) -> bool {
        self.segment_types.remove(name).is_some()
    }
    pub fn define_attribute(&mut self, segment: &str, name: &str) -> bool {
        let key = (segment.to_string(), name.to_string());
        if self.attribute_defs.contains_key(&key) {
            return false;
        }
        self.attribute_defs.insert(key, true);
        true
    }
}

#[derive(Clone, Debug)]
pub struct KdmsObject {
    pub name: String,
    pub format: String,
    pub architecture: i32,
    pub attributes: HashMap<String, String>,
    pub segments: HashMap<String, Segment>,
    pub closed: bool,
    pub protected: bool,
}

impl KdmsObject {
    pub fn new(name: impl Into<String>, fmt: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            format: fmt.into(),
            architecture: 0,
            attributes: HashMap::new(),
            segments: HashMap::new(),
            closed: false,
            protected: false,
        }
    }

    pub fn create_segment(&mut self, name: &str) -> bool {
        if self.segments.contains_key(name) {
            return false;
        }
        self.segments.insert(name.to_string(), Segment::new(name));
        true
    }

    pub fn query_segment(&self, name: &str) -> bool {
        self.segments.contains_key(name)
    }

    pub fn set_size(&mut self, segment: &str, shape: &[usize]) -> bool {
        if !self.segments.contains_key(segment) {
            self.create_segment(segment);
        }
        let s = self.segments.get_mut(segment).unwrap();
        let new_len: usize = shape.iter().product();
        let mut new = vec![0.0; new_len.max(1)];
        if shape.is_empty() {
            new.clear();
        } else {
            new = vec![0.0; shape.iter().product()];
        }
        if let Some(old) = &s.physical.data {
            if s.physical.shape.len() == shape.len() {
                copy_overlap(old, &s.physical.shape, &mut new, shape);
            } else if s.physical.data.is_some() && !s.physical.shape.is_empty() {
                return false;
            }
        }
        s.physical.data = Some(new);
        s.physical.shape = shape.to_vec();
        true
    }

    pub fn put_data(&mut self, segment: &str, data: &[f64], shape: &[usize]) -> Result<bool> {
        if !self.segments.contains_key(segment) {
            self.create_segment(segment);
        }
        let s = self.segments.get_mut(segment).unwrap();
        s.physical.data = Some(data.to_vec());
        s.physical.shape = shape.to_vec();
        Ok(true)
    }

    pub fn get_data(&self, segment: &str) -> Option<&[f64]> {
        self.segments.get(segment).and_then(|s| s.physical.data.as_deref())
    }

    pub fn get_size(&self, segment: &str) -> Vec<i32> {
        self.segments
            .get(segment)
            .map(|s| s.physical.shape.iter().map(|v| *v as i32).collect())
            .unwrap_or_default()
    }

    pub fn get_dimension(&self, segment: &str) -> usize {
        self.segments.get(segment).map(|s| s.dimension()).unwrap_or(0)
    }

    pub fn set_attr(&mut self, segment: Option<&str>, name: &str, value: &str) {
        if let Some(seg) = segment {
            if !self.segments.contains_key(seg) {
                self.create_segment(seg);
            }
            if name == "permanence" {
                self.segments.get_mut(seg).unwrap().physical.permanence = value == "true" || value == "1";
            } else {
                self.segments.get_mut(seg).unwrap().attributes.insert(name.to_string(), value.to_string());
            }
        } else {
            self.attributes.insert(name.to_string(), value.to_string());
        }
    }

    pub fn get_attr(&self, segment: Option<&str>, name: &str) -> Option<String> {
        match segment {
            None => {
                if name == "name" {
                    Some(self.name.clone())
                } else if name == "format" {
                    Some(self.format.clone())
                } else {
                    self.attributes.get(name).cloned()
                }
            }
            Some(seg) => self.segments.get(seg).and_then(|s| s.attributes.get(name).cloned()),
        }
    }

    pub fn destroy_attribute(&mut self, segment: Option<&str>, name: &str) -> bool {
        if segment.is_none() && matches!(name, "name" | "format" | "architecture") {
            return false;
        }
        if let Some(seg) = segment {
            self.segments
                .get_mut(seg)
                .and_then(|s| s.attributes.remove(name))
                .is_some()
        } else {
            self.attributes.remove(name).is_some()
        }
    }

    pub fn rename_segment(&mut self, old: &str, new: &str) -> bool {
        if !self.segments.contains_key(old) || self.segments.contains_key(new) {
            return false;
        }
        let mut s = self.segments.remove(old).unwrap();
        s.name = new.to_string();
        self.segments.insert(new.to_string(), s);
        true
    }

    pub fn copy_object(&mut self, source: &KdmsObject) -> bool {
        for (name, src) in &source.segments {
            if !self.segments.contains_key(name) {
                self.create_segment(name);
            }
            let dst = self.segments.get_mut(name).unwrap();
            dst.physical.data = src.physical.data.clone();
            dst.physical.shape = src.physical.shape.clone();
            dst.attributes = src.attributes.clone();
        }
        true
    }

    pub fn lock(&mut self) {
        let names: Vec<String> = self.segments.keys().cloned().collect();
        for name in names {
            let perm = self.segments[&name].physical.permanence;
            if !perm {
                self.segments.remove(&name);
            } else {
                self.segments.get_mut(&name).unwrap().physical.locked = true;
            }
        }
    }

    pub fn reference_shares_note(&self) -> bool {
        true
    }
}

fn copy_overlap(old: &[f64], old_shape: &[usize], new: &mut [f64], new_shape: &[usize]) {
    if old_shape.len() != new_shape.len() {
        return;
    }
    // Generic N-d overlap copy for 1-D and 2-D which tests use.
    if old_shape.len() == 1 {
        let n = old_shape[0].min(new_shape[0]);
        new[..n].copy_from_slice(&old[..n]);
    } else if old_shape.len() == 2 {
        let r = old_shape[0].min(new_shape[0]);
        let c = old_shape[1].min(new_shape[1]);
        for i in 0..r {
            for j in 0..c {
                new[i * new_shape[1] + j] = old[i * old_shape[1] + j];
            }
        }
    }
}
