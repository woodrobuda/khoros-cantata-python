use ndarray::{ArrayD, IxDyn};
use num_complex::Complex64;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as Json};

/// Dynamic runtime value matching the Python reconstruction's mixed scalars,
/// sequences, arrays, maps, and nested objects.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    I64(i64),
    F64(f64),
    C64(Complex64),
    Str(String),
    List(Vec<Value>),
    Map(Vec<(String, Value)>),
    F64Array { shape: Vec<usize>, data: Vec<f64> },
    I64Array { shape: Vec<usize>, data: Vec<i64> },
    C64Array { shape: Vec<usize>, data: Vec<Complex64> },
    Bytes(Vec<u8>),
}

impl Value {
    pub fn from_f64_array(a: ArrayD<f64>) -> Self {
        let shape = a.shape().to_vec();
        let data = a.iter().copied().collect();
        Self::F64Array { shape, data }
    }

    pub fn from_i64_array(a: ArrayD<i64>) -> Self {
        let shape = a.shape().to_vec();
        let data = a.iter().copied().collect();
        Self::I64Array { shape, data }
    }

    pub fn from_c64_array(a: ArrayD<Complex64>) -> Self {
        let shape = a.shape().to_vec();
        let data = a.iter().copied().collect();
        Self::C64Array { shape, data }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::F64(v) => Some(*v),
            Value::I64(v) => Some(*v as f64),
            Value::Bool(v) => Some(if *v { 1.0 } else { 0.0 }),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::I64(v) => Some(*v),
            Value::F64(v) => Some(*v as i64),
            Value::Bool(v) => Some(if *v { 1 } else { 0 }),
            _ => None,
        }
    }

    pub fn truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Bool(v) => *v,
            Value::I64(v) => *v != 0,
            Value::F64(v) => *v != 0.0,
            Value::C64(v) => v.norm() != 0.0,
            Value::Str(s) => !s.is_empty(),
            Value::List(v) => !v.is_empty(),
            Value::Map(v) => !v.is_empty(),
            Value::F64Array { data, .. } => !data.is_empty(),
            Value::I64Array { data, .. } => !data.is_empty(),
            Value::C64Array { data, .. } => !data.is_empty(),
            Value::Bytes(b) => !b.is_empty(),
        }
    }

    pub fn to_f64_vec(&self) -> Vec<f64> {
        match self {
            Value::F64Array { data, .. } => data.clone(),
            Value::I64Array { data, .. } => data.iter().map(|v| *v as f64).collect(),
            Value::C64Array { data, .. } => data.iter().map(|v| v.re).collect(),
            Value::List(items) => items.iter().filter_map(|v| v.as_f64()).collect(),
            other => other.as_f64().into_iter().collect(),
        }
    }

    pub fn to_c64_array(&self) -> ArrayD<Complex64> {
        match self {
            Value::C64Array { shape, data } => {
                ArrayD::from_shape_vec(IxDyn(shape), data.clone()).unwrap_or_else(|_| ArrayD::zeros(IxDyn(&[0])))
            }
            Value::F64Array { shape, data } => ArrayD::from_shape_vec(
                IxDyn(shape),
                data.iter().map(|v| Complex64::new(*v, 0.0)).collect(),
            )
            .unwrap_or_else(|_| ArrayD::zeros(IxDyn(&[0]))),
            Value::I64Array { shape, data } => ArrayD::from_shape_vec(
                IxDyn(shape),
                data.iter().map(|v| Complex64::new(*v as f64, 0.0)).collect(),
            )
            .unwrap_or_else(|_| ArrayD::zeros(IxDyn(&[0]))),
            Value::List(items) => {
                let data: Vec<Complex64> = items
                    .iter()
                    .map(|v| Complex64::new(v.as_f64().unwrap_or(0.0), 0.0))
                    .collect();
                ArrayD::from_shape_vec(IxDyn(&[data.len()]), data).unwrap()
            }
            other => ArrayD::from_elem(IxDyn(&[1]), Complex64::new(other.as_f64().unwrap_or(0.0), 0.0)),
        }
    }

    pub fn to_f64_array(&self) -> ArrayD<f64> {
        match self {
            Value::F64Array { shape, data } => {
                ArrayD::from_shape_vec(IxDyn(shape), data.clone()).unwrap_or_else(|_| ArrayD::zeros(IxDyn(&[0])))
            }
            Value::I64Array { shape, data } => ArrayD::from_shape_vec(
                IxDyn(shape),
                data.iter().map(|v| *v as f64).collect(),
            )
            .unwrap_or_else(|_| ArrayD::zeros(IxDyn(&[0]))),
            Value::List(items) => {
                let data: Vec<f64> = items.iter().map(|v| v.as_f64().unwrap_or(0.0)).collect();
                ArrayD::from_shape_vec(IxDyn(&[data.len()]), data).unwrap()
            }
            other => ArrayD::from_elem(IxDyn(&[1]), other.as_f64().unwrap_or(0.0)),
        }
    }

    pub fn map_get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Map(items) => items.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn to_json(&self) -> Json {
        match self {
            Value::Null => Json::Null,
            Value::Bool(v) => json!(v),
            Value::I64(v) => json!(v),
            Value::F64(v) => json!(v),
            Value::C64(v) => json!({"re": v.re, "im": v.im}),
            Value::Str(v) => json!(v),
            Value::List(items) => Json::Array(items.iter().map(|v| v.to_json()).collect()),
            Value::Map(items) => {
                let mut m = serde_json::Map::new();
                for (k, v) in items {
                    m.insert(k.clone(), v.to_json());
                }
                Json::Object(m)
            }
            Value::F64Array { shape, data } => json!({"shape": shape, "data": data}),
            Value::I64Array { shape, data } => json!({"shape": shape, "data": data}),
            Value::C64Array { shape, data } => json!({
                "shape": shape,
                "re": data.iter().map(|v| v.re).collect::<Vec<_>>(),
                "im": data.iter().map(|v| v.im).collect::<Vec<_>>(),
            }),
            Value::Bytes(b) => json!(b),
        }
    }
}

impl From<f64> for Value {
    fn from(v: f64) -> Self {
        Value::F64(v)
    }
}
impl From<i64> for Value {
    fn from(v: i64) -> Self {
        Value::I64(v)
    }
}
impl From<bool> for Value {
    fn from(v: bool) -> Self {
        Value::Bool(v)
    }
}
impl From<String> for Value {
    fn from(v: String) -> Self {
        Value::Str(v)
    }
}
impl From<&str> for Value {
    fn from(v: &str) -> Self {
        Value::Str(v.to_string())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Stats {
    pub mean: f64,
    pub variance: f64,
    pub std: f64,
    pub minimum: f64,
    pub maximum: f64,
    pub sum: f64,
    pub points: i64,
}
