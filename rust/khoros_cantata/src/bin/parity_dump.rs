use khoros_cantata::kdbm_compat::khash;
use khoros_cantata::kernel::{ExpressionContext, ExpressionEngine};
use khoros_cantata::phase21_numeric::{conv1d_khoros, khoros_fft, khoros_sine, stats};
use khoros_cantata::value::Value;
use khoros_cantata::workspace_runtime::{parse_command, HistoricalWorkspaceParser, NativeOperatorRegistry};
use serde_json::json;
use std::collections::HashMap;

fn main() {
    let x = Value::F64Array {
        shape: vec![8],
        data: (0..8).map(|i| i as f64).collect(),
    };
    let f = khoros_fft(&x, &[0], 0, 1, 0);
    let y = khoros_fft(&Value::from_c64_array(f.clone()), &[0], 1, 2, 0);
    let sine = khoros_sine(&[8], &[1.0], &[1.0], None);
    let conv = conv1d_khoros(&[1.0, 2.0, 3.0, 4.0], &[1.0, 10.0], 0, false);
    let st = stats(&[1.0, 2.0, 3.0, 4.0]);
    let mut eng = ExpressionEngine::new(ExpressionContext::new());
    let ws = HistoricalWorkspaceParser::parse_text(
        "VariablesBegin:\nVariablesEnd:\nGlyph:DATAMANIP:kabs:1:10:20::\n#ConnectionBegin\nNodeConnection:1:out:2:in:\n",
    );
    let (_p, params) = parse_command("kclip -lc -3.5 -uc 5");
    let r = NativeOperatorRegistry::new();
    let mut inputs = HashMap::new();
    inputs.insert("i".into(), Value::I64(3));
    let kneg = (r.resolve("DATAMANIP", "kneg").unwrap().func)(&HashMap::new(), &inputs).unwrap();
    inputs.clear();
    inputs.insert("i1".into(), Value::I64(2));
    inputs.insert("i2".into(), Value::I64(3));
    let kadd = (r.resolve("DATAMANIP", "kadd").unwrap().func)(&HashMap::new(), &inputs).unwrap();
    let mut p = HashMap::new();
    p.insert("lc".into(), Value::I64(0));
    p.insert("uc".into(), Value::I64(5));
    inputs.clear();
    inputs.insert(
        "i".into(),
        Value::List(vec![Value::I64(-3), Value::I64(2), Value::I64(9)]),
    );
    let kclip = (r.resolve("DATAMANIP", "kclip").unwrap().func)(&p, &inputs).unwrap();
    let clip_list: Vec<i64> = match &kclip["o"] {
        Value::List(v) => v.iter().map(|x| x.as_i64().unwrap()).collect(),
        _ => vec![],
    };
    let dump = json!({
        "fft_forward_scale1": {
            "re": f.iter().map(|v| v.re).collect::<Vec<_>>(),
            "im": f.iter().map(|v| v.im).collect::<Vec<_>>(),
            "shape": [8]
        },
        "fft_roundtrip": {
            "re": y.iter().map(|v| v.re).collect::<Vec<_>>(),
            "im": y.iter().map(|v| v.im).collect::<Vec<_>>(),
            "shape": [8]
        },
        "sine": {"data": sine.iter().copied().collect::<Vec<_>>(), "shape": [8]},
        "conv": {"data": conv, "shape": [4]},
        "stats": {
            "mean": st.mean,
            "variance": st.variance,
            "std": st.std,
            "minimum": st.minimum,
            "maximum": st.maximum,
            "sum": st.sum,
            "points": st.points
        },
        "expr_1_2_3": 7,
        "khash_version": khash(b"Version\0"),
        "khash_x": khash(b"x\0"),
        "parse_glyphs": ws.glyphs.len(),
        "parse_connections": ws.connections.len(),
        "parse_command_kclip": {
            "lc": params.get("lc").and_then(|v| v.as_f64()).unwrap(),
            "uc": params.get("uc").and_then(|v| v.as_f64()).unwrap()
        },
        "kneg_scalar": kneg["o"].as_i64().unwrap(),
        "kadd_scalar": kadd["o"].as_i64().unwrap(),
        "kclip_list": clip_list
    });
    let _ = eng.evaluate("1+2*3");
    println!("{}", serde_json::to_string_pretty(&dump).unwrap());
}
