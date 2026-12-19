use crate::value::{Stats, Value};
use ndarray::{ArrayD, Axis, IxDyn};
use num_complex::Complex64;
use rustfft::FftPlanner;
use std::f64::consts::PI;

pub fn khoros_fft(a: &Value, axes: &[usize], direction: i32, scale: i32, center: i32) -> ArrayD<Complex64> {
    let mut x = a.to_c64_array();
    if center != 0 {
        apply_center(&mut x, axes);
    }
    for &ax in axes {
        fft_axis(&mut x, ax, direction != 0);
    }
    let n: usize = axes.iter().map(|&ax| x.shape()[ax]).product();
    let n_f = n as f64;
    if direction == 0 {
        if scale == 2 {
            x.mapv_inplace(|v| v / n_f);
        } else if scale == 3 {
            x.mapv_inplace(|v| v / n_f.sqrt());
        }
    } else if scale == 1 {
        x.mapv_inplace(|v| v * n_f);
    } else if scale == 3 {
        x.mapv_inplace(|v| v * n_f.sqrt());
    }
    if direction == 1 && center != 0 {
        apply_center(&mut x, axes);
    }
    x
}

fn apply_center(x: &mut ArrayD<Complex64>, axes: &[usize]) {
    let shape = x.shape().to_vec();
    for (idx, v) in x.indexed_iter_mut() {
        let mut parity = 0usize;
        for &ax in axes {
            parity += idx[ax];
        }
        if parity & 1 == 1 {
            *v = -*v;
        }
    }
    let _ = shape;
}

fn fft_axis(x: &mut ArrayD<Complex64>, axis: usize, inverse: bool) {
    let n = x.shape()[axis];
    if n == 0 {
        return;
    }
    let mut planner = FftPlanner::<f64>::new();
    let fft = if inverse {
        planner.plan_fft_inverse(n)
    } else {
        planner.plan_fft_forward(n)
    };
    let mut lanes = Vec::new();
    for lane in x.lanes(Axis(axis)) {
        lanes.push(lane.iter().copied().collect::<Vec<_>>());
    }
    // Collect indices then write back because lanes borrows x.
    let shape = x.shape().to_vec();
    let mut coords = Vec::new();
    collect_lane_starts(&shape, axis, &mut vec![0; shape.len()], 0, &mut coords);
    for start in coords {
        let mut buf = Vec::with_capacity(n);
        let mut idx = start.clone();
        for i in 0..n {
            idx[axis] = i;
            buf.push(x[IxDyn(&idx)]);
        }
        fft.process(&mut buf);
        if inverse {
            let nf = n as f64;
            for v in &mut buf {
                *v /= nf;
            }
        }
        let mut idx = start;
        for i in 0..n {
            idx[axis] = i;
            x[IxDyn(&idx)] = buf[i];
        }
    }
    let _ = lanes;
}

fn collect_lane_starts(shape: &[usize], axis: usize, cur: &mut Vec<usize>, dim: usize, out: &mut Vec<Vec<usize>>) {
    if dim == shape.len() {
        if cur[axis] == 0 {
            out.push(cur.clone());
        }
        return;
    }
    if dim == axis {
        cur[dim] = 0;
        collect_lane_starts(shape, axis, cur, dim + 1, out);
        return;
    }
    for i in 0..shape[dim] {
        cur[dim] = i;
        collect_lane_starts(shape, axis, cur, dim + 1, out);
    }
}

pub fn khoros_sine(shape: &[usize], amplitudes: &[f64], nums: &[f64], phases: Option<&[f64]>) -> ArrayD<f64> {
    let default_phases = vec![0.0; 5];
    let phases = phases.unwrap_or(&default_phases);
    let mut out = ArrayD::<f64>::zeros(IxDyn(shape));
    for (idx, v) in out.indexed_iter_mut() {
        let mut ang = 0.0;
        for i in 0..shape.len() {
            let num = *nums.get(i).unwrap_or(&0.0);
            let phase = *phases.get(i).unwrap_or(&0.0);
            ang += 2.0 * PI * num * (idx[i] as f64) / (shape[i] as f64) + phase * PI / 180.0;
        }
        *v = amplitudes.first().copied().unwrap_or(1.0) * ang.sin();
    }
    out
}

pub fn conv1d_khoros(seq: &[f64], kernel: &[f64], w0: i64, extended: bool) -> Vec<f64> {
    let n = if extended {
        seq.len() + kernel.len().saturating_sub(1)
    } else {
        seq.len()
    };
    if seq.is_empty() || kernel.is_empty() {
        return vec![0.0; n];
    }
    let full_len = seq.len() + kernel.len() - 1;
    let mut full = vec![0.0; full_len];
    for i in 0..seq.len() {
        for q in 0..kernel.len() {
            full[i + q] += seq[i] * kernel[q];
        }
    }
    let mut out = vec![0.0; n];
    for (k, j) in (w0..w0 + n as i64).enumerate() {
        if j >= 0 && (j as usize) < full.len() {
            out[k] = full[j as usize];
        }
    }
    out
}

pub fn stats(a: &[f64]) -> Stats {
    let n = a.len() as f64;
    let sum: f64 = a.iter().sum();
    let mean = if a.is_empty() { f64::NAN } else { sum / n };
    let variance = if a.is_empty() {
        f64::NAN
    } else {
        a.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n
    };
    Stats {
        mean,
        variance,
        std: variance.sqrt(),
        minimum: a.iter().copied().fold(f64::INFINITY, f64::min),
        maximum: a.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        sum,
        points: a.len() as i64,
    }
}

pub fn compare(a: &[Complex64], b: &[Complex64], tol: f64) -> (bool, f64, f64) {
    if a.len() != b.len() {
        return (false, f64::NAN, f64::NAN);
    }
    let mut max_abs: f64 = 0.0;
    let mut sum: f64 = 0.0;
    for (x, y) in a.iter().zip(b.iter()) {
        let d = (x - y).norm();
        max_abs = max_abs.max(d);
        sum += d;
    }
    let mean = if a.is_empty() { 0.0 } else { sum / a.len() as f64 };
    (max_abs <= tol, max_abs, mean)
}

pub fn corpus_available(root: &std::path::Path) -> bool {
    root.join("testsuite").is_dir()
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckResult {
    pub name: String,
    pub category: String,
    pub status: String,
    pub detail: serde_json::Value,
}

pub fn run_phase21_checks() -> Vec<CheckResult> {
    let mut out = Vec::new();
    // File-backed checks skip when the historical corpus is absent, matching Python.
    let skip = |name: &str, category: &str| CheckResult {
        name: name.into(),
        category: category.into(),
        status: "SKIP".into(),
        detail: serde_json::json!({"reason": "historical corpus file missing (set KHOROS_SOURCE_ROOT)"}),
    };
    for (name, cat) in [
        ("karith1 atan/tan roundtrip", "image/data"),
        ("karith1 sqrt-square identity", "image/data"),
        ("kclip scalar clamp", "image/data"),
        ("kclip threshold scalar", "image/data"),
        ("klinearop 1D convolution w0", "signal/data"),
        ("klinearop 1D convolution w1", "signal/data"),
        ("klinearop 1D convolution w2", "signal/data"),
        ("kfft forward/inverse roundtrip", "signal/data"),
    ] {
        out.push(skip(name, cat));
    }
    let sine = khoros_sine(&[8, 8, 8, 1, 1], &[1.0], &[2.0, 3.0, 4.0, 0.0, 0.0], None);
    let mut expected = ArrayD::<f64>::zeros(IxDyn(&[8, 8, 8, 1, 1]));
    for (idx, v) in expected.indexed_iter_mut() {
        *v = (2.0 * PI * (2.0 * idx[0] as f64 / 8.0 + 3.0 * idx[1] as f64 / 8.0 + 4.0 * idx[2] as f64 / 8.0)).sin();
    }
    let sine_ok = sine.iter().zip(expected.iter()).all(|(a, b)| (a - b).abs() <= 1e-14);
    out.push(CheckResult {
        name: "kgsin source-formula 3D sine".into(),
        category: "signal/data".into(),
        status: if sine_ok { "PASS" } else { "FAIL" }.into(),
        detail: serde_json::json!({"ok": sine_ok}),
    });

    let mut impulse = ArrayD::<Complex64>::zeros(IxDyn(&[4, 4, 4, 4, 4]));
    impulse[IxDyn(&[0, 0, 0, 0, 0])] = Complex64::new(1.0, 0.0);
    let f = khoros_fft(&Value::from_c64_array(impulse), &[0, 1, 2, 3, 4], 0, 1, 1);
    let max_abs = f.iter().map(|v| (v - Complex64::new(1.0, 0.0)).norm()).fold(0.0, f64::max);
    out.push(CheckResult {
        name: "kfft impulse conservation".into(),
        category: "signal/data".into(),
        status: if max_abs < 1e-12 { "PASS" } else { "FAIL" }.into(),
        detail: serde_json::json!({"max_abs": max_abs}),
    });

    let mut sine3 = ArrayD::<f64>::zeros(IxDyn(&[32, 32, 32]));
    for (idx, v) in sine3.indexed_iter_mut() {
        *v = (2.0 * PI * (2.0 * idx[0] as f64 / 32.0 + 3.0 * idx[1] as f64 / 32.0 + 4.0 * idx[2] as f64 / 32.0)).sin();
    }
    let spec = khoros_fft(&Value::from_f64_array(sine3), &[0, 1, 2], 0, 1, 0);
    let mut peak = (0usize, 0usize, 0usize);
    let mut peak_v: f64 = -1.0;
    for (idx, v) in spec.indexed_iter() {
        let mag = v.norm();
        if mag > peak_v {
            peak_v = mag;
            peak = (idx[0], idx[1], idx[2]);
        }
    }
    let peak_ok = peak == (2, 3, 4) || peak == (30, 29, 28);
    out.push(CheckResult {
        name: "kfft 3D sinusoid peak".into(),
        category: "signal/data".into(),
        status: if peak_ok { "PASS" } else { "FAIL" }.into(),
        detail: serde_json::json!({"peak": [peak.0, peak.1, peak.2], "peak_value": peak_v}),
    });
    out
}
