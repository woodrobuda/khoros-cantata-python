use crate::phase21_numeric::{conv1d_khoros, khoros_fft, khoros_sine, stats};
use crate::value::Value;
use crate::workspace_runtime::NativeOperatorRegistry;
use std::collections::HashMap;

fn shape_from(p: &HashMap<String, Value>) -> Vec<usize> {
    let mut dims: Vec<usize> = ["wsize", "hsize", "dsize", "tsize", "esize"]
        .iter()
        .map(|k| p.get(*k).and_then(|v| v.as_i64()).unwrap_or(1) as usize)
        .collect();
    while dims.len() > 1 && *dims.last().unwrap() == 1 {
        dims.pop();
    }
    dims
}

pub fn register_all(reg: &mut NativeOperatorRegistry) {
    reg.register("DATAMANIP", "kfft", op_kfft);
    reg.register("DATAMANIP", "kgsin", op_kgsin);
    reg.register("DATAMANIP", "kstats", op_kstats);
    reg.register("DATAMANIP", "klinearop", op_klinearop);
    reg.register("DATAMANIP", "kgconst", op_kgconst);
    reg.register("DATAMANIP", "kimpulse", op_kimpulse);
    reg.register("SIGNAL", "kema", op_kema);
    reg.register("SIGNAL", "kdiff", op_kdiff);
    reg.register("SIGNAL", "kdelay", op_kdelay);
    reg.register("SIGNAL", "kspectrum", op_kspectrum);
    reg.register("SIGNAL", "kcross", op_kcross);
    reg.register("IMAGE", "ithresh", op_ithresh);
    reg.register("CTRL", "kif", op_kif);
}

fn op_kif(_p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> crate::error::Result<HashMap<String, Value>> {
    let mut o = HashMap::new();
    o.insert("o".into(), i.get("i").cloned().unwrap_or(Value::Bool(true)));
    o.insert("true".into(), Value::Bool(true));
    Ok(o)
}

fn op_kfft(p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> crate::error::Result<HashMap<String, Value>> {
    let x = i.get("i").cloned().unwrap_or(Value::Null);
    let arr = x.to_f64_array();
    let mut axes = Vec::new();
    for (a, k) in ["w", "h", "d", "t", "e"].iter().enumerate() {
        if p.get(*k).map(|v| v.truthy()).unwrap_or(false) && a < arr.ndim() {
            axes.push(a);
        }
    }
    if axes.is_empty() {
        axes.push(0);
    }
    let dir = p.get("dir").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
    let scale = p.get("scale").and_then(|v| v.as_i64()).unwrap_or(1) as i32;
    let center = p.get("center").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
    let f = khoros_fft(&x, &axes, dir, scale, center);
    let mut o = HashMap::new();
    o.insert("o".into(), Value::from_c64_array(f));
    Ok(o)
}

fn op_kgsin(p: &HashMap<String, Value>, _i: &HashMap<String, Value>) -> crate::error::Result<HashMap<String, Value>> {
    let shape = shape_from(p);
    let amp = p.get("amp").and_then(|v| v.as_f64()).unwrap_or(1.0);
    let nums: Vec<f64> = ["wnum", "hnum", "dnum", "tnum", "enum"]
        .iter()
        .take(shape.len())
        .map(|k| p.get(*k).and_then(|v| v.as_f64()).unwrap_or(0.0))
        .collect();
    let phases: Vec<f64> = ["wphase", "hphase", "dphase", "tphase", "ephase"]
        .iter()
        .take(shape.len())
        .map(|k| p.get(*k).and_then(|v| v.as_f64()).unwrap_or(0.0))
        .collect();
    let a = khoros_sine(&shape, &[amp], &nums, Some(&phases));
    let mut o = HashMap::new();
    o.insert("o".into(), Value::from_f64_array(a));
    Ok(o)
}

fn op_kstats(_p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> crate::error::Result<HashMap<String, Value>> {
    let x = i.get("i").cloned().unwrap_or(Value::Null).to_f64_vec();
    let s = stats(&x);
    let mut m = HashMap::new();
    m.insert("o".into(), Value::Map(vec![
        ("mean".into(), Value::F64(s.mean)),
        ("variance".into(), Value::F64(s.variance)),
        ("std".into(), Value::F64(s.std)),
        ("minimum".into(), Value::F64(s.minimum)),
        ("maximum".into(), Value::F64(s.maximum)),
        ("sum".into(), Value::F64(s.sum)),
        ("points".into(), Value::I64(s.points)),
    ]));
    Ok(m)
}

fn op_klinearop(p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> crate::error::Result<HashMap<String, Value>> {
    let a = i.get("i1").or_else(|| i.get("i")).cloned().unwrap_or(Value::Null).to_f64_vec();
    let b = i.get("i2").cloned().unwrap_or(Value::Null).to_f64_vec();
    let w0 = p.get("w0").and_then(|v| v.as_i64()).unwrap_or(0);
    let ext = p.get("ext").map(|v| v.truthy()).unwrap_or(false);
    let y = conv1d_khoros(&a, &b, w0, ext);
    let mut o = HashMap::new();
    o.insert("o".into(), Value::F64Array { shape: vec![y.len()], data: y });
    Ok(o)
}

fn op_kgconst(p: &HashMap<String, Value>, _i: &HashMap<String, Value>) -> crate::error::Result<HashMap<String, Value>> {
    let shape = shape_from(p);
    let real = p.get("real").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let n: usize = shape.iter().product();
    let mut o = HashMap::new();
    o.insert("o".into(), Value::F64Array { shape, data: vec![real; n] });
    Ok(o)
}

fn op_kimpulse(p: &HashMap<String, Value>, _i: &HashMap<String, Value>) -> crate::error::Result<HashMap<String, Value>> {
    let shape = shape_from(p);
    let n: usize = shape.iter().product::<usize>().max(1);
    let mut data = vec![0.0; n];
    let off = p.get("woff").and_then(|v| v.as_i64()).unwrap_or(0) as usize;
    let amp = p.get("amp").and_then(|v| v.as_f64()).unwrap_or(1.0);
    if off < data.len() {
        data[off] = amp;
    }
    let mut o = HashMap::new();
    o.insert("o".into(), Value::F64Array { shape, data });
    Ok(o)
}

fn op_kema(p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> crate::error::Result<HashMap<String, Value>> {
    let x = i.get("i").cloned().unwrap_or(Value::Null).to_f64_vec();
    let alpha = if let Some(a) = p.get("alpha").and_then(|v| v.as_f64()) {
        a
    } else if let Some(span) = p.get("span").and_then(|v| v.as_f64()) {
        2.0 / (span + 1.0)
    } else {
        0.5
    };
    let mut y = Vec::with_capacity(x.len());
    let mut prev = 0.0;
    for (k, v) in x.iter().enumerate() {
        prev = if k == 0 { *v } else { alpha * *v + (1.0 - alpha) * prev };
        y.push(prev);
    }
    let mut o = HashMap::new();
    o.insert("o".into(), Value::F64Array { shape: vec![y.len()], data: y });
    Ok(o)
}

fn op_kdiff(_p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> crate::error::Result<HashMap<String, Value>> {
    let x = i.get("i").cloned().unwrap_or(Value::Null).to_f64_vec();
    let mut y = vec![0.0; x.len()];
    for k in 1..x.len() {
        y[k] = x[k] - x[k - 1];
    }
    let mut o = HashMap::new();
    o.insert("o".into(), Value::F64Array { shape: vec![y.len()], data: y });
    Ok(o)
}

fn op_kdelay(p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> crate::error::Result<HashMap<String, Value>> {
    let x = i.get("i").cloned().unwrap_or(Value::Null).to_f64_vec();
    let n = p.get("n").and_then(|v| v.as_i64()).unwrap_or(1) as usize;
    let fill = p.get("fill").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let mut y = vec![fill; x.len()];
    for k in n..x.len() {
        y[k] = x[k - n];
    }
    let mut o = HashMap::new();
    o.insert("o".into(), Value::F64Array { shape: vec![y.len()], data: y });
    Ok(o)
}

fn op_kspectrum(_p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> crate::error::Result<HashMap<String, Value>> {
    let x = i.get("i").cloned().unwrap_or(Value::Null);
    let f = khoros_fft(&x, &[0], 0, 1, 0);
    let data: Vec<f64> = f.iter().map(|v| v.norm()).collect();
    let mut o = HashMap::new();
    o.insert("o".into(), Value::F64Array { shape: vec![data.len()], data });
    Ok(o)
}

fn op_kcross(_p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> crate::error::Result<HashMap<String, Value>> {
    let a = i.get("i1").cloned().unwrap_or(Value::Null).to_f64_vec();
    let b = i.get("i2").cloned().unwrap_or(Value::Null).to_f64_vec();
    let n = a.len().min(b.len());
    let mut y = vec![0.0; n];
    for k in 1..n {
        let prev = a[k - 1] - b[k - 1];
        let cur = a[k] - b[k];
        y[k] = if prev <= 0.0 && cur > 0.0 {
            1.0
        } else if prev >= 0.0 && cur < 0.0 {
            -1.0
        } else {
            0.0
        };
    }
    let mut o = HashMap::new();
    o.insert("o".into(), Value::F64Array { shape: vec![y.len()], data: y });
    Ok(o)
}

fn op_ithresh(p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> crate::error::Result<HashMap<String, Value>> {
    let x = i.get("i").cloned().unwrap_or(Value::Null);
    let arr = x.to_f64_array();
    let lval = p.get("lval").and_then(|v| v.as_f64()).unwrap_or(0.5);
    let data: Vec<f64> = arr.iter().map(|v| if *v >= lval { 1.0 } else { 0.0 }).collect();
    let mut o = HashMap::new();
    o.insert(
        "o".into(),
        Value::F64Array {
            shape: arr.shape().to_vec(),
            data,
        },
    );
    Ok(o)
}
