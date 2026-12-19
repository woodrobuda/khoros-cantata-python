use crate::error::{CantataError, Result};
use crate::kernel::{DataObject, Node, Port, Workspace};
use crate::value::Value;
use regex::Regex;
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct HistoricalGlyph {
    pub toolbox: String,
    pub oname: String,
    pub name: String,
    pub ident: i64,
    pub x: i64,
    pub y: i64,
    pub variables: String,
    pub command: String,
}

#[derive(Clone, Debug)]
pub struct HistoricalConnection {
    pub out_id: i64,
    pub out_port: String,
    pub in_id: i64,
    pub in_port: String,
}

#[derive(Clone, Debug, Default)]
pub struct HistoricalWorkspace {
    pub glyphs: Vec<HistoricalGlyph>,
    pub connections: Vec<HistoricalConnection>,
    pub variables: HashMap<String, Value>,
    pub annotations: Vec<String>,
}

fn lstrip_minus_isdigit(s: &str) -> bool {
    s.strip_prefix('-').unwrap_or(s).chars().all(|c| c.is_ascii_digit()) && !s.strip_prefix('-').unwrap_or(s).is_empty()
}

fn parse_literal(v: &str) -> Value {
    let t = v.trim();
    if t == "True" || t == "true" {
        return Value::Bool(true);
    }
    if t == "False" || t == "false" {
        return Value::Bool(false);
    }
    if (t.starts_with('\'') && t.ends_with('\'')) || (t.starts_with('"') && t.ends_with('"')) {
        return Value::Str(t[1..t.len() - 1].to_string());
    }
    if t.contains('.') {
        if let Ok(f) = t.parse::<f64>() {
            return Value::F64(f);
        }
    }
    if let Ok(i) = t.parse::<i64>() {
        return Value::I64(i);
    }
    if let Ok(f) = t.parse::<f64>() {
        return Value::F64(f);
    }
    Value::Str(t.to_string())
}

pub struct HistoricalWorkspaceParser;

impl HistoricalWorkspaceParser {
    pub fn parse_path(path: impl AsRef<Path>) -> Result<HistoricalWorkspace> {
        let text = std::fs::read_to_string(path)?;
        Ok(Self::parse_text(&text))
    }

    pub fn parse_text(text: &str) -> HistoricalWorkspace {
        let lines: Vec<&str> = text.lines().collect();
        let mut out = HistoricalWorkspace::default();
        let mut i = 0;
        let mut mode: Option<&str> = None;
        let bare_conn = Regex::new(r"^\d+:").unwrap();
        while i < lines.len() {
            let line = lines[i].trim();
            i += 1;
            if line.is_empty() {
                continue;
            }
            if line == "#GlyphBegin" || line == "#ConnectionBegin" {
                mode = Some(if line.contains("Glyph") { "glyph" } else { "connection" });
                continue;
            }
            if line == "#ConnectionEnd" || line == "#GlyphEnd" {
                mode = None;
                continue;
            }
            if line.starts_with('#') && !line.starts_with("#Annotations") && !line.starts_with("#Variables") {
                continue;
            }
            if line == "#AnnotationsBegin" {
                while i < lines.len() && lines[i].trim() != "#AnnotationsEnd" {
                    if !lines[i].trim().is_empty() {
                        out.annotations.push(lines[i].trim_end().to_string());
                    }
                    i += 1;
                }
                if i < lines.len() {
                    i += 1;
                }
                continue;
            }
            if line == "VariablesBegin:" {
                while i < lines.len() && lines[i].trim() != "VariablesEnd:" {
                    let s = lines[i].trim();
                    i += 1;
                    if s.is_empty() || s.starts_with('#') || !s.contains('=') {
                        continue;
                    }
                    let (k, v) = s.split_once('=').unwrap();
                    out.variables.insert(k.to_string(), parse_literal(v));
                }
                if i < lines.len() {
                    i += 1;
                }
                continue;
            }
            if line.starts_with("Glyph:") {
                let q: Vec<&str> = line.splitn(9, ':').collect();
                if q.len() >= 8 && !lstrip_minus_isdigit(q[3]) && lstrip_minus_isdigit(q[4]) {
                    if let (Ok(ident), Ok(x), Ok(y)) = (q[4].parse::<i64>(), q[5].parse::<i64>(), q[6].parse::<i64>()) {
                        out.glyphs.push(HistoricalGlyph {
                            toolbox: q[1].into(),
                            oname: q[2].into(),
                            name: if q[3].is_empty() { q[2].into() } else { q[3].into() },
                            ident,
                            x,
                            y,
                            variables: q[7].into(),
                            command: if q.len() > 8 { q[8].into() } else { String::new() },
                        });
                        continue;
                    }
                }
                let p: Vec<&str> = line.splitn(9, ':').collect();
                if p.len() >= 8 {
                    if let (Ok(ident), Ok(x), Ok(y)) = (p[3].parse::<i64>(), p[4].parse::<i64>(), p[5].parse::<i64>()) {
                        out.glyphs.push(HistoricalGlyph {
                            toolbox: p[1].into(),
                            oname: p[2].into(),
                            name: p[2].into(),
                            ident,
                            x,
                            y,
                            variables: p[6].into(),
                            command: if p.len() > 8 {
                                p[7..].join(":")
                            } else {
                                p[7].into()
                            },
                        });
                    }
                }
                continue;
            }
            if line.starts_with("Conditional:") {
                let p: Vec<&str> = line.splitn(9, ':').collect();
                if p.len() >= 8 {
                    if let (Ok(ident), Ok(x), Ok(y)) = (p[4].parse::<i64>(), p[5].parse::<i64>(), p[6].parse::<i64>()) {
                        out.glyphs.push(HistoricalGlyph {
                            toolbox: p[1].into(),
                            oname: p[2].into(),
                            name: p[3].into(),
                            ident,
                            x,
                            y,
                            variables: p[7].into(),
                            command: if p.len() > 8 { p[8].into() } else { String::new() },
                        });
                    }
                }
                continue;
            }
            if mode == Some("glyph") && !line.starts_with("Glyph:") && !line.starts_with("Conditional:") && line.contains(':') {
                let p: Vec<&str> = line.splitn(7, ':').collect();
                if p.len() >= 6 {
                    if let (Ok(ident), Ok(x), Ok(y)) = (p[2].parse::<i64>(), p[3].parse::<i64>(), p[4].parse::<i64>()) {
                        out.glyphs.push(HistoricalGlyph {
                            toolbox: p[0].into(),
                            oname: p[1].into(),
                            name: p[1].into(),
                            ident,
                            x,
                            y,
                            variables: String::new(),
                            command: p[5].into(),
                        });
                    }
                }
                continue;
            }
            if line.starts_with("Connection:") || (mode == Some("connection") && bare_conn.is_match(line)) {
                let s = line.strip_prefix("Connection:").unwrap_or(line);
                let p: Vec<&str> = s.split(':').collect();
                if p.len() >= 4 {
                    if let (Ok(a), Ok(b)) = (p[0].parse::<i64>(), p[2].parse::<i64>()) {
                        out.connections.push(HistoricalConnection {
                            out_id: a,
                            out_port: p[1].into(),
                            in_id: b,
                            in_port: p[3].into(),
                        });
                    }
                }
                continue;
            }
            if line.starts_with("NodeConnection:") {
                let p: Vec<&str> = line.split(':').collect();
                if p.len() >= 5 {
                    if let (Ok(a), Ok(b)) = (p[1].parse::<i64>(), p[3].parse::<i64>()) {
                        out.connections.push(HistoricalConnection {
                            out_id: a,
                            out_port: p[2].into(),
                            in_id: b,
                            in_port: p[4].into(),
                        });
                    }
                }
            }
        }
        out
    }
}

fn shlex_split(command: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for c in command.chars() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            } else {
                cur.push(c);
            }
            continue;
        }
        if c == '\'' || c == '"' {
            quote = Some(c);
            continue;
        }
        if c.is_whitespace() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            continue;
        }
        cur.push(c);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

pub fn parse_command(command: &str) -> (Vec<String>, HashMap<String, Value>) {
    if command.trim().is_empty() {
        return (vec![], HashMap::new());
    }
    let toks = shlex_split(command);
    let mut program = String::new();
    let mut args = Vec::new();
    let mut started = false;
    for t in toks {
        if !started && !t.starts_with('-') {
            program = Path::new(&t)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or(t.clone());
            started = true;
            continue;
        }
        started = true;
        args.push(t);
    }
    let neg_num = Regex::new(r"^-\d*\.?\d+([eE][-+]?\d+)?$").unwrap();
    let mut params = HashMap::new();
    let mut i = 0;
    while i < args.len() {
        let t = &args[i];
        if t.starts_with('-') {
            let k = t.trim_start_matches('-').to_string();
            let nxt = args.get(i + 1);
            if let Some(n) = nxt {
                if !n.starts_with('-') || neg_num.is_match(n) {
                    params.insert(k, parse_literal(n));
                    i += 2;
                    continue;
                }
            }
            params.insert(k, Value::Bool(true));
            i += 1;
        } else {
            i += 1;
        }
    }
    let prog = if program.is_empty() { vec![] } else { vec![program] };
    (prog, params)
}

pub type OperatorFn = fn(&HashMap<String, Value>, &HashMap<String, Value>) -> Result<HashMap<String, Value>>;

#[derive(Clone)]
pub struct NativeOperator {
    pub func: OperatorFn,
}

#[derive(Clone, Default)]
pub struct NativeOperatorRegistry {
    ops: HashMap<(String, String), NativeOperator>,
}

impl NativeOperatorRegistry {
    pub fn new() -> Self {
        let mut r = Self { ops: HashMap::new() };
        r.register_defaults();
        r
    }

    pub fn register(&mut self, tb: &str, oname: &str, func: OperatorFn) {
        self.ops.insert((tb.to_uppercase(), oname.to_lowercase()), NativeOperator { func });
    }

    pub fn resolve(&self, tb: &str, oname: &str) -> Option<&NativeOperator> {
        self.ops
            .get(&(tb.to_uppercase(), oname.to_lowercase()))
            .or_else(|| self.ops.get(&("*".into(), oname.to_lowercase())))
    }

    fn register_defaults(&mut self) {
        self.register("DATAMANIP", "kneg", op_kneg);
        self.register("DATAMANIP", "kabs", op_kabs);
        self.register("DATAMANIP", "ksqr", op_ksqr);
        self.register("DATAMANIP", "ksqrt", op_ksqrt);
        self.register("DATAMANIP", "krecip", op_krecip);
        self.register("DATAMANIP", "kcbrt", op_kcbrt);
        self.register("DATAMANIP", "kcube", op_kcube);
        self.register("DATAMANIP", "kfloor", op_kfloor);
        self.register("DATAMANIP", "ktruncate", op_ktrunc);
        self.register("DATAMANIP", "kbitnot", op_kbitnot);
        self.register("DATAMANIP", "kadd", op_kadd);
        self.register("DATAMANIP", "ksub", op_ksub);
        self.register("DATAMANIP", "kmul", op_kmul);
        self.register("DATAMANIP", "kdiv", op_kdiv);
        self.register("DATAMANIP", "kclip", op_kclip);
        self.register("DATAMANIP", "kclipout", op_kclip);
        self.register("DATAMANIP", "kmegaclip", op_kmega);
        self.register("DATAMANIP", "kcmplx2real", op_c2r);
        self.register("*", "identity", op_ident);
        crate::operators::register_all(self);
        let names: Vec<(String, String)> = self.ops.keys().cloned().collect();
        for (tb, name) in names {
            if tb != "*" && !self.ops.contains_key(&("*".into(), name.clone())) {
                if let Some(op) = self.ops.get(&(tb, name.clone())).cloned() {
                    self.ops.insert(("*".into(), name), op);
                }
            }
        }
    }
}

fn unary_map(inputs: &HashMap<String, Value>, f: impl Fn(f64) -> f64, as_int: bool) -> HashMap<String, Value> {
    let x = inputs.get("i").cloned().unwrap_or(Value::Null);
    let mut out = HashMap::new();
    match x {
        Value::I64(v) if as_int => {
            out.insert("o".into(), Value::I64(f(v as f64) as i64));
        }
        Value::I64(v) => {
            out.insert("o".into(), Value::I64(f(v as f64) as i64));
        }
        Value::F64(v) => {
            out.insert("o".into(), if as_int { Value::I64(f(v) as i64) } else { Value::F64(f(v)) });
        }
        other => {
            let data: Vec<f64> = other.to_f64_vec().into_iter().map(f).collect();
            if as_int {
                out.insert(
                    "o".into(),
                    Value::I64Array {
                        shape: vec![data.len()],
                        data: data.iter().map(|v| *v as i64).collect(),
                    },
                );
            } else {
                out.insert(
                    "o".into(),
                    Value::F64Array {
                        shape: vec![data.len()],
                        data,
                    },
                );
            }
        }
    }
    out
}

fn op_kneg(_p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> Result<HashMap<String, Value>> {
    Ok(unary_map(i, |v| -v, false))
}
fn op_kabs(_p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> Result<HashMap<String, Value>> {
    Ok(unary_map(i, |v| v.abs(), false))
}
fn op_ksqr(_p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> Result<HashMap<String, Value>> {
    Ok(unary_map(i, |v| v * v, false))
}
fn op_ksqrt(_p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> Result<HashMap<String, Value>> {
    Ok(unary_map(i, |v| v.sqrt(), false))
}
fn op_krecip(_p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> Result<HashMap<String, Value>> {
    Ok(unary_map(i, |v| 1.0 / v, false))
}
fn op_kcbrt(_p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> Result<HashMap<String, Value>> {
    Ok(unary_map(i, |v| v.cbrt(), false))
}
fn op_kcube(_p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> Result<HashMap<String, Value>> {
    Ok(unary_map(i, |v| v * v * v, false))
}
fn op_kfloor(_p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> Result<HashMap<String, Value>> {
    Ok(unary_map(i, |v| v.floor(), true))
}
fn op_ktrunc(_p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> Result<HashMap<String, Value>> {
    Ok(unary_map(i, |v| v.trunc(), true))
}
fn op_kbitnot(_p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> Result<HashMap<String, Value>> {
    Ok(unary_map(i, |v| !(v as i64) as f64, true))
}

fn binary_with(p: &HashMap<String, Value>, i: &HashMap<String, Value>, f: impl Fn(f64, f64) -> f64) -> HashMap<String, Value> {
    let a = i.get("i1").cloned().unwrap_or(Value::Null);
    let b = i
        .get("i2")
        .cloned()
        .unwrap_or_else(|| p.get("real").cloned().unwrap_or(Value::I64(0)));
    let mut out = HashMap::new();
    match (&a, &b) {
        (Value::I64(x), Value::I64(y)) => {
            out.insert("o".into(), Value::I64(f(*x as f64, *y as f64) as i64));
        }
        _ => {
            let av = a.to_f64_vec();
            let bv = b.to_f64_vec();
            if av.len() == 1 && bv.len() > 1 {
                let data: Vec<f64> = bv.iter().map(|y| f(av[0], *y)).collect();
                out.insert("o".into(), Value::F64Array { shape: vec![data.len()], data });
            } else if bv.len() == 1 && av.len() > 1 {
                let data: Vec<f64> = av.iter().map(|x| f(*x, bv[0])).collect();
                out.insert("o".into(), Value::F64Array { shape: vec![data.len()], data });
            } else if av.len() == 1 && bv.len() == 1 {
                out.insert("o".into(), Value::F64(f(av[0], bv[0])));
            } else {
                let n = av.len().min(bv.len());
                let data: Vec<f64> = (0..n).map(|k| f(av[k], bv[k])).collect();
                out.insert("o".into(), Value::F64Array { shape: vec![data.len()], data });
            }
        }
    }
    out
}

fn op_kadd(p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> Result<HashMap<String, Value>> {
    Ok(binary_with(p, i, |a, b| a + b))
}
fn op_ksub(p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> Result<HashMap<String, Value>> {
    Ok(binary_with(p, i, |a, b| a - b))
}
fn op_kmul(p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> Result<HashMap<String, Value>> {
    Ok(binary_with(p, i, |a, b| a * b))
}
fn op_kdiv(p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> Result<HashMap<String, Value>> {
    Ok(binary_with(p, i, |a, b| a / b))
}

fn clip_one(v: f64, lc: Option<f64>, uc: Option<f64>) -> f64 {
    let mut x = v;
    if let Some(lo) = lc {
        x = x.max(lo);
    }
    if let Some(hi) = uc {
        x = x.min(hi);
    }
    x
}

fn op_kclip(p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> Result<HashMap<String, Value>> {
    let lc = p.get("lc").and_then(|v| v.as_f64());
    let uc = p.get("uc").and_then(|v| v.as_f64());
    if let (Some(lo), Some(hi)) = (lc, uc) {
        if lo > hi {
            return Err(CantataError::msg("kclip: lower bound exceeds upper bound"));
        }
    }
    let x = i.get("i").cloned().unwrap_or(Value::Null);
    let mut out = HashMap::new();
    match x {
        Value::I64(v) => {
            out.insert("o".into(), Value::I64(clip_one(v as f64, lc, uc) as i64));
        }
        Value::F64(v) => {
            out.insert("o".into(), Value::F64(clip_one(v, lc, uc)));
        }
        Value::List(items) => {
            let clipped: Vec<Value> = items
                .iter()
                .map(|v| {
                    let n = clip_one(v.as_f64().unwrap_or(0.0), lc, uc);
                    if matches!(v, Value::I64(_)) && lc.map(|x| x.fract() == 0.0).unwrap_or(true) {
                        Value::I64(n as i64)
                    } else {
                        Value::F64(n)
                    }
                })
                .collect();
            out.insert("o".into(), Value::List(clipped));
        }
        other => {
            let data: Vec<f64> = other.to_f64_vec().into_iter().map(|v| clip_one(v, lc, uc)).collect();
            out.insert("o".into(), Value::F64Array { shape: vec![data.len()], data });
        }
    }
    Ok(out)
}

fn op_kmega(_p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> Result<HashMap<String, Value>> {
    let mut o = HashMap::new();
    o.insert("o".into(), i.get("i").cloned().unwrap_or(Value::Null));
    Ok(o)
}
fn op_ident(_p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> Result<HashMap<String, Value>> {
    op_kmega(_p, i)
}
fn op_c2r(p: &HashMap<String, Value>, i: &HashMap<String, Value>) -> Result<HashMap<String, Value>> {
    let x = i.get("i").cloned().unwrap_or(Value::Null);
    let arr = x.to_c64_array();
    let data: Vec<f64> = if p.get("logmag1").map(|v| v.truthy()).unwrap_or(false) || p.get("mag").map(|v| v.truthy()).unwrap_or(false)
    {
        arr.iter().map(|v| v.norm()).collect()
    } else {
        arr.iter().map(|v| v.re).collect()
    };
    let mut o = HashMap::new();
    o.insert(
        "om".into(),
        Value::F64Array {
            shape: arr.shape().to_vec(),
            data,
        },
    );
    Ok(o)
}

pub fn example_registry() -> NativeOperatorRegistry {
    let mut r = NativeOperatorRegistry::new();
    r.register("SAMPLEDATA", "images", |_, _| {
        let mut o = HashMap::new();
        o.insert(
            "image".into(),
            Value::List(vec![
                Value::I64(0),
                Value::I64(32),
                Value::I64(64),
                Value::I64(128),
                Value::I64(200),
                Value::I64(255),
            ]),
        );
        Ok(o)
    });
    r.register("SAMPLEDATA", "rgbimages", |_, _| {
        let mut o = HashMap::new();
        o.insert(
            "rgbimage".into(),
            Value::List(vec![
                Value::I64(0),
                Value::I64(32),
                Value::I64(64),
                Value::I64(128),
                Value::I64(200),
                Value::I64(255),
            ]),
        );
        Ok(o)
    });
    r.register("SAMPLEDATA", "signals", |_, _| {
        let mut o = HashMap::new();
        o.insert(
            "signal".into(),
            Value::List(vec![Value::F64(0.0), Value::F64(1.0), Value::F64(0.0), Value::F64(-1.0)]),
        );
        Ok(o)
    });
    r.register("ENVISION", "putimage", |_, _| Ok(HashMap::new()));
    r.register("ENVISION", "puticon", |_, _| Ok(HashMap::new()));
    r.register("ENVISION", "putplot2", |_, _| Ok(HashMap::new()));
    r
}

pub struct WorkspaceExecutor {
    pub registry: NativeOperatorRegistry,
}

impl WorkspaceExecutor {
    pub fn new(registry: NativeOperatorRegistry) -> Self {
        Self { registry }
    }

    pub fn restore(&self, hws: &HistoricalWorkspace) -> Result<Workspace> {
        let mut ws = Workspace::new();
        let mut nodes: HashMap<i64, String> = HashMap::new();
        for g in &hws.glyphs {
            let mut n = Node::new(g.ident.to_string());
            n.context.insert("toolbox".into(), Value::Str(g.toolbox.clone()));
            n.context.insert("oname".into(), Value::Str(g.oname.clone()));
            n.context.insert("name".into(), Value::Str(g.name.clone()));
            n.context.insert("command".into(), Value::Str(g.command.clone()));
            let tb = g.toolbox.clone();
            let oname = g.oname.clone();
            let command = g.command.clone();
            // Store execution metadata; actual call happens in a dispatcher keyed by node.
            n.context.insert("_tb".into(), Value::Str(tb));
            n.context.insert("_oname".into(), Value::Str(oname));
            n.context.insert("_command".into(), Value::Str(command));
            n.executor = Some(execute_registered);
            ws.add(n);
            nodes.insert(g.ident, g.ident.to_string());
        }
        // stash registry on workspace via a thread-local during execute
        for c in &hws.connections {
            if !nodes.contains_key(&c.out_id) || !nodes.contains_key(&c.in_id) {
                continue;
            }
            let out_id = c.out_id.to_string();
            let in_id = c.in_id.to_string();
            {
                let n = ws.nodes.get_mut(&out_id).unwrap();
                n.outputs
                    .entry(c.out_port.clone())
                    .or_insert_with(|| Port::new(&c.out_port, &out_id, "output"));
            }
            {
                let n = ws.nodes.get_mut(&in_id).unwrap();
                n.inputs
                    .entry(c.in_port.clone())
                    .or_insert_with(|| Port::new(&c.in_port, &in_id, "input"));
            }
            let already = ws
                .nodes
                .get(&out_id)
                .and_then(|n| n.outputs.get(&c.out_port))
                .and_then(|p| p.connection);
            if already.is_none() {
                ws.connect(&out_id, &c.out_port, &in_id, &c.in_port)?;
            } else {
                // fan-out: additional connection records
                let token = ws.transport.put(DataObject::default());
                let idx = ws.connections.len();
                ws.connections.push(crate::kernel::Connection {
                    output_node: out_id.clone(),
                    output_port: c.out_port.clone(),
                    input_node: in_id.clone(),
                    input_port: c.in_port.clone(),
                    token: Some(token),
                });
                ws.nodes.get_mut(&in_id).unwrap().inputs.get_mut(&c.in_port).unwrap().connection = Some(idx);
            }
        }
        for (k, v) in &hws.variables {
            ws.expression_context.set(k.clone(), v.clone());
        }
        Ok(ws)
    }

    pub fn execute(&self, hws: &HistoricalWorkspace) -> Result<Workspace> {
        REGISTRY.with(|r| *r.borrow_mut() = Some(self.registry.clone()));
        let mut ws = self.restore(hws)?;
        let ok = ws.run()?;
        REGISTRY.with(|r| *r.borrow_mut() = None);
        if !ok {
            return Err(CantataError::msg(ws.error.clone().unwrap_or_else(|| "workspace execution failed".into())));
        }
        Ok(ws)
    }
}

thread_local! {
    static REGISTRY: std::cell::RefCell<Option<NativeOperatorRegistry>> = std::cell::RefCell::new(None);
}

fn execute_registered(ws: &mut Workspace, node_id: &str) -> Result<()> {
    let (tb, oname, command, inputs) = {
        let n = ws.nodes.get(node_id).unwrap();
        let tb = match n.context.get("_tb") {
            Some(Value::Str(s)) => s.clone(),
            _ => String::new(),
        };
        let oname = match n.context.get("_oname") {
            Some(Value::Str(s)) => s.clone(),
            _ => String::new(),
        };
        let command = match n.context.get("_command") {
            Some(Value::Str(s)) => s.clone(),
            _ => String::new(),
        };
        let mut inputs = HashMap::new();
        for (k, p) in &n.inputs {
            if p.dav {
                if let Some(d) = &p.data {
                    inputs.insert(k.clone(), d.value.clone());
                }
            }
        }
        (tb, oname, command, inputs)
    };
    let (_prog, params) = parse_command(&command);
    let result = REGISTRY.with(|r| {
        let guard = r.borrow();
        let reg = guard.as_ref().ok_or_else(|| CantataError::msg("registry missing"))?;
        let op = reg
            .resolve(&tb, &oname)
            .ok_or_else(|| CantataError::MissingOperator(tb.clone(), oname.clone()))?;
        (op.func)(&params, &inputs)
    })?;
    for (name, val) in result {
        {
            let n = ws.nodes.get_mut(node_id).unwrap();
            n.outputs
                .entry(name.clone())
                .or_insert_with(|| Port::new(&name, node_id, "output"));
        }
        ws.publish(node_id, &name, DataObject {
            value: val,
            temporary: true,
            protected: false,
            modified: true,
        });
        // fan-out to extra connections from this output
        let extras: Vec<(String, String)> = ws
            .connections
            .iter()
            .filter(|c| c.output_node == node_id && c.output_port == name)
            .skip(1)
            .map(|c| (c.input_node.clone(), c.input_port.clone()))
            .collect();
        let data = ws.nodes[node_id].outputs[&name].data.clone();
        if let Some(d) = data {
            for (in_node, in_port) in extras {
                if let Some(n) = ws.nodes.get_mut(&in_node) {
                    if let Some(p) = n.inputs.get_mut(&in_port) {
                        p.data = Some(d.clone());
                        p.dav = true;
                    }
                }
            }
        }
    }
    Ok(())
}
