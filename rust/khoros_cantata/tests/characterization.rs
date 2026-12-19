use khoros_cantata::cms::{prog_type, read_cms, read_toolbox_db, write_cms};
use khoros_cantata::ir::IrStore;
use khoros_cantata::kdbm_compat::{decode_typed_i32, decode_typed_strings, encode_typed_i32, encode_typed_strings, khash, Kdbm, MAGIC};
use khoros_cantata::kdms_object::{KdmsObject, KdmsRegistry};
use khoros_cantata::kernel::*;
use khoros_cantata::kforms_compat::{parse_file, parse_uis};
use khoros_cantata::phase21_numeric::*;
use khoros_cantata::value::Value;
use khoros_cantata::viff::{read_viff, write_viff, ViffObject, COOKIE, VERSION};
use khoros_cantata::workspace_runtime::*;
use khoros_cantata::examples::{emit_all_runs, financial_stream, list_examples, medical_phantom, parse_and_run_example, rf_stream};
use std::collections::HashMap;
use tempfile::tempdir;

#[test]
fn memory_transport_tokens() {
    let mut t = MemoryTransport::default();
    let a = t.put(DataObject::new(Value::I64(1)));
    let b = t.put(DataObject::new(Value::I64(2)));
    assert_eq!(a, "mem:1");
    assert_eq!(b, "mem:2");
    t.delete(&a);
    assert!(t.get(&a).is_err());
}

#[test]
fn linear_workspace_runs() {
    let mut ws = Workspace::new();
    let mut src = Node::new("src");
    src.outputs.insert("o".into(), Port::new("o", "src", "output"));
    src.executor = Some(|ws, id| {
        ws.publish(id, "o", DataObject::new(Value::I64(42)));
        Ok(())
    });
    let mut dst = Node::new("dst");
    dst.inputs.insert("i".into(), Port::new("i", "dst", "input"));
    dst.executor = Some(|ws, id| {
        let v = ws.nodes[id].inputs["i"].consume()?;
        ws.nodes.get_mut(id).unwrap().context.insert("got".into(), v);
        Ok(())
    });
    ws.add(src);
    ws.add(dst);
    ws.connect("src", "o", "dst", "i").unwrap();
    assert!(ws.run().unwrap());
    assert_eq!(ws.nodes["dst"].context["got"], Value::I64(42));
}

#[test]
fn stall_and_reconnect_and_consume() {
    let mut ws = Workspace::new();
    let mut n = Node::new("a");
    n.inputs.insert("i".into(), Port::new("i", "a", "input"));
    ws.add(n);
    assert!(!ws.run().unwrap());
    assert!(ws.error.as_deref().unwrap().contains("stalled"));

    let p = Port::new("i", "z", "input");
    assert!(p.consume().is_err());
}

#[test]
fn procedure_conditional_loop() {
    let mut child = Workspace::new();
    let mut c = Node::new("c");
    c.executor = Some(|ws, id| {
        ws.nodes.get_mut(id).unwrap().context.insert("ran".into(), Value::Bool(true));
        Ok(())
    });
    child.add(c);
    let mut parent = Workspace::new();
    parent.add(procedure_node("p", child));
    assert!(parent.run().unwrap());

    let mut ws = Workspace::new();
    let mut cn = conditional_node("if", pred_true);
    cn.outputs.insert("true".into(), Port::new("true", "if", "output"));
    cn.outputs.insert("false".into(), Port::new("false", "if", "output"));
    cn.outputs.insert("other".into(), Port::new("other", "if", "output"));
    ws.add(cn);
    assert!(ws.run().unwrap());
    assert_eq!(ws.nodes["if"].context["branch"], Value::Bool(true));
    assert!(ws.nodes["if"].outputs["true"].dav);
    assert!(!ws.nodes["if"].outputs["false"].dav);
    assert!(ws.nodes["if"].outputs["other"].dav);

    let mut child = Workspace::new();
    child.add(Node::new("x"));
    let mut ws = Workspace::new();
    ws.add(loop_node("L", child, always_true, Some(3)));
    assert!(ws.run().unwrap());
    assert_eq!(ws.nodes["L"].context["iterations"], Value::I64(3));
}

#[test]
fn expression_engine_parity() {
    let mut eng = ExpressionEngine::new(ExpressionContext::new());
    assert_eq!(eng.evaluate("1+2*3").unwrap(), Value::I64(7));
    assert_eq!(eng.evaluate("(1+2)*3").unwrap(), Value::I64(9));
    assert_eq!(eng.evaluate("a=4").unwrap(), Value::I64(4));
    assert_eq!(eng.evaluate("a+1").unwrap(), Value::I64(5));
    assert_eq!(eng.evaluate("1==1").unwrap(), Value::Bool(true));
    assert_eq!(eng.evaluate("!0").unwrap(), Value::Bool(true));
    assert_eq!(eng.evaluate("-5").unwrap(), Value::I64(-5));
    assert_eq!(eng.evaluate("1&&0").unwrap(), Value::Bool(false));
    assert_eq!(eng.evaluate("1||0").unwrap(), Value::Bool(true));
    assert_eq!(eng.evaluate("10%3").unwrap(), Value::I64(1));
    assert_eq!(eng.evaluate("2.5+1").unwrap(), Value::F64(3.5));
    assert_eq!(eng.evaluate("").unwrap(), Value::Null);
    assert!(eng.evaluate("missing").is_err());
    assert!(eng.evaluate("1 2").is_err());
}

#[test]
fn parser_layouts() {
    let ws = HistoricalWorkspaceParser::parse_text(
        "VariablesBegin:\nVariablesEnd:\nGlyph:DATAMANIP:kabs:1:10:20::\n#ConnectionBegin\nNodeConnection:1:out:2:in:\n",
    );
    assert_eq!(ws.glyphs.len(), 1);
    assert_eq!(ws.glyphs[0].ident, 1);
    assert_eq!(ws.connections[0].out_port, "out");

    let ws = HistoricalWorkspaceParser::parse_text(
        "#GlyphBegin\nGlyph:DATAMANIP:kfft::7:185:225:: -dir 0 -center 1 -scale 1 -w \nGlyph:DATAMANIP:kmul::55:385:105:: \n#GlyphEnd\nNodeConnection:7:o:55:i1:\n",
    );
    assert_eq!(ws.glyphs.iter().map(|g| (g.oname.as_str(), g.ident)).collect::<Vec<_>>(), vec![("kfft", 7), ("kmul", 55)]);

    let ws = HistoricalWorkspaceParser::parse_text("Connection:1:o:2:i:\nGlyph:DATAMANIP:kabs:1:0:0::\n");
    assert_eq!(ws.connections.len(), 1);

    let ws = HistoricalWorkspaceParser::parse_text("#GlyphBegin\nDATAMANIP:kabs:1:10:20:kabs\n#GlyphEnd\n");
    assert_eq!(ws.glyphs[0].command, "kabs");

    let ws = HistoricalWorkspaceParser::parse_text("#ConnectionBegin\n1:o:2:i:\n#ConnectionEnd\n");
    assert_eq!(ws.connections[0].in_port, "i");

    let ws = HistoricalWorkspaceParser::parse_text("Conditional:CTRL:kif:if1:1:0:0:: -expr 1\n");
    assert_eq!(ws.glyphs[0].name, "if1");

    let ws = HistoricalWorkspaceParser::parse_text(
        "VariablesBegin:\nx=3\ny=1.5\nz='hi'\n# comment\nbad\nVariablesEnd:\n#AnnotationsBegin\nhello\nworld\n#AnnotationsEnd\nGlyph:DATAMANIP:kabs:1:0:0::\n",
    );
    assert_eq!(ws.variables["x"], Value::I64(3));
    assert_eq!(ws.annotations, vec!["hello".to_string(), "world".to_string()]);
}

#[test]
fn parse_command_parity() {
    let (p, m) = parse_command("kclip -lc -3.5 -uc 5");
    assert_eq!(p, vec!["kclip".to_string()]);
    assert_eq!(m["lc"], Value::F64(-3.5));
    let (p, m) = parse_command("/usr/bin/kfft -dir 0 -w");
    assert_eq!(p, vec!["kfft".to_string()]);
    assert_eq!(m["w"], Value::Bool(true));
}

#[test]
fn registry_defaults() {
    let r = NativeOperatorRegistry::new();
    let mut inputs = HashMap::new();
    inputs.insert("i".into(), Value::I64(3));
    let out = (r.resolve("DATAMANIP", "kneg").unwrap().func)(&HashMap::new(), &inputs).unwrap();
    assert_eq!(out["o"], Value::I64(-3));
    inputs.insert("i1".into(), Value::I64(2));
    inputs.insert("i2".into(), Value::I64(3));
    let out = (r.resolve("DATAMANIP", "kadd").unwrap().func)(&HashMap::new(), &inputs).unwrap();
    assert_eq!(out["o"], Value::I64(5));
    let mut p = HashMap::new();
    p.insert("lc".into(), Value::I64(0));
    p.insert("uc".into(), Value::I64(5));
    inputs.insert("i".into(), Value::List(vec![Value::I64(-3), Value::I64(2), Value::I64(9)]));
    let out = (r.resolve("DATAMANIP", "kclip").unwrap().func)(&p, &inputs).unwrap();
    assert_eq!(
        out["o"],
        Value::List(vec![Value::I64(0), Value::I64(2), Value::I64(5)])
    );
    assert!(r.resolve("*", "kfft").is_some());
    assert!(r.resolve("NOPE", "nope").is_none());
}

#[test]
fn executor_fanout() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("fan.wksp");
    std::fs::write(
        &path,
        "Glyph:SAMPLEDATA:signals:1:0:0::\nGlyph:DATAMANIP:kneg:2:0:0::\nGlyph:DATAMANIP:kabs:3:0:0::\nNodeConnection:1:signal:2:i:\nNodeConnection:1:signal:3:i:\n",
    )
    .unwrap();
    let hws = HistoricalWorkspaceParser::parse_path(&path).unwrap();
    let ws = WorkspaceExecutor::new(example_registry()).execute(&hws).unwrap();
    let neg = ws.nodes["2"].outputs["o"].data.as_ref().unwrap().value.to_f64_vec();
    let abs = ws.nodes["3"].outputs["o"].data.as_ref().unwrap().value.to_f64_vec();
    assert_eq!(neg, vec![0.0, -1.0, 0.0, 1.0]);
    assert_eq!(abs, vec![0.0, 1.0, 0.0, 1.0]);
}

#[test]
fn fft_sine_conv_stats() {
    let x = Value::F64Array {
        shape: vec![8],
        data: (0..8).map(|i| i as f64).collect(),
    };
    let f = khoros_fft(&x, &[0], 0, 1, 0);
    assert!((f[0].re - 28.0).abs() < 1e-9);
    let y = khoros_fft(&Value::from_c64_array(f), &[0], 1, 2, 0);
    for i in 0..8 {
        assert!((y[i].re - i as f64).abs() < 1e-9);
    }
    let s = khoros_sine(&[8], &[1.0], &[1.0], None);
    assert!((s[2] - 1.0).abs() < 1e-12);
    let c = conv1d_khoros(&[1.0, 2.0, 3.0, 4.0], &[1.0, 10.0], 0, false);
    assert_eq!(c, vec![1.0, 12.0, 23.0, 34.0]);
    let st = stats(&[1.0, 2.0, 3.0, 4.0]);
    assert_eq!(st.mean, 2.5);
    assert_eq!(st.points, 4);
    let checks = run_phase21_checks();
    assert!(checks.iter().any(|c| c.name.contains("kgsin") && c.status == "PASS"));
}

#[test]
fn kdbm_viff_cms_roundtrip() {
    assert_eq!(khash(b"Version\0"), 935102333);
    assert_eq!(khash(b"x\0"), 255986347);
    let raw = encode_typed_i32(&[1, 2, 3], true);
    assert_eq!(decode_typed_i32(&raw, 3, true), vec![1, 2, 3]);
    let raws = encode_typed_strings(&["ab", "c"]);
    assert_eq!(decode_typed_strings(&raws, 2), vec!["ab".to_string(), "c".to_string()]);

    let dir = tempdir().unwrap();
    let dbp = dir.path().join("db");
    let mut db = Kdbm::write_records(
        &dbp,
        vec![
            (b"Version\0".to_vec(), b"2.0b\0".to_vec()),
            (b"hello\0".to_vec(), b"world\0".to_vec()),
        ],
        8,
    )
    .unwrap();
    assert_eq!(db.header.header_magic, MAGIC);
    assert_eq!(db.get_str("hello").unwrap().unwrap(), b"world\0");

    let mut obj = ViffObject::default();
    {
        let s = obj.segment("value");
        s.data_f64 = Some((0..6).map(|i| i as f64).collect());
        s.size = vec![2, 3];
        s.dimension = 2;
        s.datatype = Some(1024);
    }
    let vp = dir.path().join("t.viff");
    write_viff(&vp, &obj).unwrap();
    let got = read_viff(&vp).unwrap();
    assert_eq!(got.version(), Some(VERSION));
    assert_eq!(got.cookie(), Some(COOKIE));
    assert_eq!(got.segments["value"].data_f64.as_ref().unwrap(), &vec![0., 1., 2., 3., 4., 5.]);

    let cp = dir.path().join("cms");
    write_cms(&cp, &[("TB_NAME", "DATAMANIP"), ("SOFTWARE_OBJECTS", "kabs:kroutine\nkadd:kroutine\n")]).unwrap();
    let attrs = read_cms(&cp).unwrap();
    assert_eq!(attrs["TB_NAME"], "DATAMANIP");
    let tb = read_toolbox_db(&cp, None).unwrap();
    assert_eq!(tb.object("kabs").unwrap().object_type, "kroutine");
    assert_eq!(prog_type("kroutine"), Some(1));
}

#[test]
fn kdms_and_uis() {
    let mut o = KdmsObject::new("n", "viff");
    assert!(o.create_segment("value"));
    assert!(!o.create_segment("value"));
    assert!(o.set_size("value", &[2, 2]));
    assert_eq!(o.get_dimension("value"), 2);
    o.put_data("value", &[0.0, 1.0, 2.0, 3.0], &[2, 2]).unwrap();
    assert_eq!(o.get_data("value").unwrap(), &[0.0, 1.0, 2.0, 3.0]);
    o.set_attr(Some("value"), "permanence", "true");
    o.create_segment("tmp");
    o.set_attr(Some("tmp"), "permanence", "false");
    o.lock();
    assert!(o.query_segment("value"));
    assert!(!o.query_segment("tmp"));

    let mut reg = KdmsRegistry::default();
    assert!(reg.define_segment("custom"));
    assert!(!reg.define_segment("custom"));

    let doc = parse_uis("-F 1 0 0 1 1 0 0 0 0 0 0 0\n-E", None, true).unwrap();
    assert_eq!(doc.records[0].kind, "startform");
    assert!(parse_uis("-E", None, true).is_err());
    let dir = tempdir().unwrap();
    let p = dir.path().join("pane.pane");
    std::fs::write(&p, "-F 1 0 0 1 1 0 0 0 0 0 0 0\n-E\n").unwrap();
    assert_eq!(parse_file(&p, true).unwrap().records[0].kind, "startform");
}

#[test]
fn examples_parse_and_run_and_ir() {
    let examples = list_examples().unwrap();
    assert!(examples.len() >= 8);
    for p in examples {
        parse_and_run_example(&p).unwrap();
    }
    let (_x, ch, obj) = rf_stream();
    assert!(ch.get("snr_db").is_some());
    assert!(obj.as_array().unwrap().iter().any(|o| o["label"] == "burst_20hz"));
    let (_p, ch, _) = financial_stream();
    assert!(ch["disclaimer"].as_str().unwrap().contains("Not financial advice"));
    let (_i, _s, ch, obj) = medical_phantom();
    assert!(ch["disclaimer"].as_str().unwrap().contains("Not medical advice"));
    assert_eq!(obj.as_array().unwrap().len(), 2);

    let dir = tempdir().unwrap();
    let store = IrStore::open(dir.path().join("ir.sqlite")).unwrap();
    let recs = emit_all_runs(&store, &dir.path().join("json")).unwrap();
    assert_eq!(recs.len(), 3);
    let q = store.query(Some("rf"), Some("burst_20hz"), None, Some("snr_db"), Some(0.0)).unwrap();
    assert_eq!(q.len(), 1);
}
