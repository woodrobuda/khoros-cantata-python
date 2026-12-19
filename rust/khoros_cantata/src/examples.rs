//! Clean-room synthetic .wksp examples and deterministic analysis runs.

use crate::error::Result;
use crate::ir::{IrStore, RunRecord};
use crate::phase21_numeric::{khoros_fft, stats};
use crate::value::Value;
use crate::workspace_runtime::{example_registry, HistoricalWorkspaceParser, WorkspaceExecutor};
use serde_json::{json, Value as Json};
use sha2::{Digest, Sha256};
use std::f64::consts::PI;
use std::path::{Path, PathBuf};

pub fn examples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/wksp")
}

pub fn list_examples() -> Result<Vec<PathBuf>> {
    let dir = examples_dir();
    let mut out = Vec::new();
    if dir.is_dir() {
        for ent in std::fs::read_dir(dir)? {
            let p = ent?.path();
            if p.extension().and_then(|s| s.to_str()) == Some("wksp") || p.extension().and_then(|s| s.to_str()) == Some("wk")
            {
                out.push(p);
            }
        }
    }
    out.sort();
    Ok(out)
}

pub fn parse_and_run_example(path: &Path) -> Result<(usize, usize)> {
    let hws = HistoricalWorkspaceParser::parse_path(path)?;
    let glyphs = hws.glyphs.len();
    let conns = hws.connections.len();
    // Examples that only use registered native operators are executed.
    if glyphs == 0 {
        return Err(crate::error::CantataError::msg(format!("no glyphs in {}", path.display())));
    }
    WorkspaceExecutor::new(example_registry()).execute(&hws)?;
    Ok((glyphs, conns))
}

struct NativeHas;
impl NativeHas {
    fn has(tb: &str, name: &str) -> bool {
        crate::workspace_runtime::NativeOperatorRegistry::new()
            .resolve(tb, name)
            .is_some()
    }
}

fn run_id(subject: &str, workflow: &str) -> String {
    let mut h = Sha256::new();
    h.update(subject.as_bytes());
    h.update(workflow.as_bytes());
    format!("{:x}", h.finalize())[..16].to_string()
}

pub fn rf_stream() -> (Vec<f64>, Json, Json) {
    let n = 256usize;
    let fs = 256.0;
    let mut x = vec![0.0; n];
    for i in 0..n {
        let t = i as f64 / fs;
        x[i] = (2.0 * PI * 32.0 * t).sin() + 0.4 * (2.0 * PI * 48.0 * t).sin();
        if (80..120).contains(&i) {
            x[i] += 1.5 * (2.0 * PI * 20.0 * t).sin();
        }
    }
    let spec = khoros_fft(&Value::F64Array { shape: vec![n], data: x.clone() }, &[0], 0, 1, 0);
    let mag: Vec<f64> = spec.iter().take(n / 2).map(|v| v.norm()).collect();
    let (peak_bin, peak) = mag
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
        .map(|(i, v)| (i, *v))
        .unwrap();
    let noise = mag.iter().copied().sum::<f64>() / mag.len() as f64;
    let snr = 20.0 * (peak / noise.max(1e-12)).log10();
    let center = peak_bin as f64 * fs / n as f64;
    let thresh = peak * 0.3;
    let occupied: Vec<usize> = mag.iter().enumerate().filter(|(_, v)| **v >= thresh).map(|(i, _)| i).collect();
    let bandwidth = if occupied.is_empty() {
        0.0
    } else {
        (occupied.last().unwrap() - occupied.first().unwrap()) as f64 * fs / n as f64
    };
    let characterization = json!({
        "spectrum_peak_bin": peak_bin,
        "center_frequency_hz": center,
        "snr_db": snr,
        "bandwidth_hz": bandwidth,
        "sample_rate_hz": fs,
        "n": n
    });
    let objects = json!([
        {"label": "emitter_tone_32hz", "kind": "emitter", "f_low_hz": 30.0, "f_high_hz": 34.0, "t_start": 0, "t_end": n},
        {"label": "burst_20hz", "kind": "burst", "f_low_hz": 18.0, "f_high_hz": 22.0, "t_start": 80, "t_end": 120}
    ]);
    (x, characterization, objects)
}

pub fn financial_stream() -> (Vec<f64>, Json, Json) {
    // Deterministic synthetic prices; analysis only, not financial advice.
    let mut px = vec![100.0];
    for i in 1..128 {
        let step = if i < 40 {
            0.15
        } else if i < 80 {
            -0.05
        } else {
            0.25
        };
        px.push(px[i - 1] + step + 0.02 * ((i as f64) * 0.3).sin());
    }
    let mut rets = Vec::new();
    for i in 1..px.len() {
        rets.push((px[i] / px[i - 1]).ln());
    }
    let st = stats(&rets);
    let vol = st.std;
    let characterization = json!({
        "mean_return": st.mean,
        "volatility": vol,
        "min_return": st.minimum,
        "max_return": st.maximum,
        "n": rets.len(),
        "disclaimer": "Analysis-only synthetic series. Not financial advice."
    });
    let objects = json!([
        {"label": "regime_uptrend_early", "kind": "regime", "t_start": 0, "t_end": 40},
        {"label": "regime_drift", "kind": "regime", "t_start": 40, "t_end": 80},
        {"label": "breakout_late", "kind": "breakout", "t_start": 80, "t_end": 127},
        {"label": "anomaly_none_synthetic", "kind": "anomaly", "t_start": 0, "t_end": 0}
    ]);
    (px, characterization, objects)
}

pub fn medical_phantom() -> (Vec<f64>, Vec<usize>, Json, Json) {
    // Synthetic X-ray/MRI-like phantom. Educational, non-clinical, not a diagnostic device.
    let w = 32usize;
    let h = 32usize;
    let mut img = vec![0.1; w * h];
    for y in 0..h {
        for x in 0..w {
            let dx = x as f64 - 10.0;
            let dy = y as f64 - 12.0;
            if dx * dx + dy * dy <= 16.0 {
                img[y * w + x] = 0.8;
            }
            let rx = x as f64 - 22.0;
            let ry = y as f64 - 20.0;
            if rx.abs() <= 3.0 && ry.abs() <= 4.0 {
                img[y * w + x] = 0.55;
            }
        }
    }
    let st = stats(&img);
    let mut edges = 0.0;
    for y in 0..h {
        for x in 1..w {
            edges += (img[y * w + x] - img[y * w + x - 1]).abs();
        }
    }
    let characterization = json!({
        "mean_intensity": st.mean,
        "std_intensity": st.std,
        "min_intensity": st.minimum,
        "max_intensity": st.maximum,
        "edge_energy": edges,
        "shape": [w, h],
        "disclaimer": "Synthetic educational phantom. Non-clinical. Not medical advice or a diagnostic device."
    });
    let objects = json!([
        {"label": "disk_region", "kind": "structure", "bbox": [6, 8, 14, 16], "confidence": 0.99, "metric": "overlap"},
        {"label": "rect_region", "kind": "structure", "bbox": [19, 16, 25, 24], "confidence": 0.97, "metric": "overlap"}
    ]);
    (img, vec![w, h], characterization, objects)
}

pub fn emit_all_runs(store: &IrStore, json_dir: &Path) -> Result<Vec<RunRecord>> {
    std::fs::create_dir_all(json_dir)?;
    let mut recs = Vec::new();
    let (_x, ch, obj) = rf_stream();
    recs.push(RunRecord {
        run_id: run_id("rf", "characterize_and_identify"),
        subject: "rf".into(),
        workflow: "characterize_and_identify".into(),
        workspace: "examples/wksp/rf_pipeline.wksp".into(),
        characterization: ch,
        objects: obj,
        metadata: json!({"synthetic": true, "clean_room": true}),
    });
    let (_p, ch, obj) = financial_stream();
    recs.push(RunRecord {
        run_id: run_id("financial", "characterize_and_identify"),
        subject: "financial".into(),
        workflow: "characterize_and_identify".into(),
        workspace: "examples/wksp/financial_pipeline.wksp".into(),
        characterization: ch,
        objects: obj,
        metadata: json!({"synthetic": true, "disclaimer": "Not financial advice."}),
    });
    let (_img, _sh, ch, obj) = medical_phantom();
    recs.push(RunRecord {
        run_id: run_id("medical", "characterize_and_identify"),
        subject: "medical".into(),
        workflow: "characterize_and_identify".into(),
        workspace: "examples/wksp/medical_pipeline.wksp".into(),
        characterization: ch,
        objects: obj,
        metadata: json!({"synthetic": true, "disclaimer": "Non-clinical educational phantom. Not medical advice."}),
    });
    for rec in &recs {
        store.insert(rec)?;
        let path = json_dir.join(format!("{}.json", rec.run_id));
        std::fs::write(path, serde_json::to_string_pretty(rec)?)?;
    }
    Ok(recs)
}
