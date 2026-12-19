use crate::error::{CantataError, Result};
use std::collections::HashMap;
use std::path::Path;

fn kind_of(code: &str) -> &'static str {
    match code {
        "F" => "startform",
        "S" => "startmaster",
        "D" => "startsubmenu",
        "M" => "startsubform",
        "d" => "subformbutton",
        "u" => "pseudo_subform",
        "n" => "masteraction",
        "G" => "startguide",
        "P" => "startpane",
        "g" => "guidebutton",
        "Q" => "quit",
        "m" => "subformaction",
        "H" => "help",
        "I" => "inputfile",
        "O" => "outputfile",
        "e" => "stdin",
        "o" => "stdout",
        "i" => "integer",
        "f" => "float",
        "h" => "double",
        "l" => "logical",
        "t" => "flag",
        "s" => "string",
        "y" => "stringlist",
        "R" => "routine",
        "T" => "toggle",
        "b" => "blank",
        "a" => "paneaction",
        "c" => "cycle",
        "x" => "list",
        "z" => "displaylist",
        "p" => "includepane",
        "k" => "includesubform",
        "C" => "mutex_group",
        "B" => "inclusive_group",
        "K" => "group",
        "w" => "workspace",
        "E" => "end",
        _ => "unknown",
    }
}

fn is_sel(kind: &str) -> bool {
    matches!(
        kind,
        "inputfile"
            | "outputfile"
            | "stdin"
            | "stdout"
            | "integer"
            | "float"
            | "double"
            | "logical"
            | "flag"
            | "string"
            | "stringlist"
            | "routine"
            | "toggle"
            | "cycle"
            | "list"
            | "displaylist"
            | "workspace"
    )
}

fn is_cont(kind: &str) -> bool {
    matches!(
        kind,
        "startform" | "startmaster" | "startsubmenu" | "startsubform" | "startguide" | "startpane" | "mutex_group" | "inclusive_group" | "group" | "toggle"
    )
}

fn shlex_split(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = s.chars().peekable();
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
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

#[derive(Clone, Debug)]
pub struct UisRecord {
    pub code: String,
    pub kind: String,
    pub raw: String,
    pub tokens: Vec<String>,
    pub fields: HashMap<String, String>,
    pub children: Vec<UisRecord>,
    pub line_no: usize,
}

impl UisRecord {
    pub fn variable(&self) -> Option<&str> {
        self.fields.get("variable").map(|s| s.as_str())
    }
}

#[derive(Clone, Debug)]
pub struct KFormsDocument {
    pub path: Option<String>,
    pub records: Vec<UisRecord>,
    pub roots: Vec<UisRecord>,
}

impl KFormsDocument {
    pub fn selections(&self) -> Vec<&UisRecord> {
        let mut out = Vec::new();
        fn walk<'a>(rs: &'a [UisRecord], out: &mut Vec<&'a UisRecord>) {
            for r in rs {
                if is_sel(&r.kind) {
                    out.push(r);
                }
                walk(&r.children, out);
            }
        }
        walk(&self.roots, &mut out);
        out
    }

    pub fn property_schema(&self) -> Vec<HashMap<String, String>> {
        self.selections()
            .into_iter()
            .map(|r| {
                let mut m = HashMap::new();
                m.insert("variable".into(), r.variable().unwrap_or("").to_string());
                m.insert("kind".into(), r.kind.clone());
                m.insert(
                    "default".into(),
                    r.fields
                        .get("default")
                        .cloned()
                        .or_else(|| r.fields.get("value").cloned())
                        .unwrap_or_default(),
                );
                m
            })
            .collect()
    }

    pub fn consolidate_args(&self, argv: &[String]) -> Vec<String> {
        let vars: HashMap<String, &UisRecord> = self
            .selections()
            .into_iter()
            .filter_map(|r| r.variable().map(|v| (v.to_string(), r)))
            .collect();
        let mut out = Vec::new();
        let mut i = 0;
        while i < argv.len() {
            let a = &argv[i];
            let rec = if a.starts_with('-') {
                vars.get(&a[1..]).copied()
            } else {
                None
            };
            if let Some(r) = rec {
                i += 1;
                if r.kind != "flag" && r.kind != "toggle" && i < argv.len() && !argv[i].starts_with('-') {
                    i += 1;
                }
            } else {
                out.push(a.clone());
                i += 1;
            }
        }
        out
    }
}

fn parse_record(line: &str, no: usize) -> UisRecord {
    let raw = line.to_string();
    let s = line.trim();
    if s.is_empty() {
        return UisRecord {
            code: String::new(),
            kind: "blankline".into(),
            raw,
            tokens: vec![],
            fields: HashMap::new(),
            children: vec![],
            line_no: no,
        };
    }
    if s.starts_with('#') {
        return UisRecord {
            code: "#".into(),
            kind: "comment".into(),
            raw,
            tokens: vec![s.to_string()],
            fields: HashMap::new(),
            children: vec![],
            line_no: no,
        };
    }
    let tok = shlex_split(s);
    if tok.is_empty() || !tok[0].starts_with('-') {
        return UisRecord {
            code: String::new(),
            kind: "metadata".into(),
            raw,
            tokens: tok,
            fields: HashMap::new(),
            children: vec![],
            line_no: no,
        };
    }
    let c = tok[0][1..].to_string();
    let mut fields = HashMap::new();
    if c == "F" && tok.len() > 7 {
        fields.insert("version".into(), tok[1].clone());
        fields.insert("activate".into(), tok[2].clone());
        fields.insert("selected".into(), tok[3].clone());
        fields.insert("geometry".into(), tok[4].clone());
        fields.insert("secondary_geometry".into(), tok[5].clone());
        fields.insert("title".into(), tok[6].clone());
        fields.insert("variable".into(), tok[7].clone());
    }
    if matches!(c.as_str(), "i" | "f" | "h") {
        let q = if c == "i" { 12 } else { 13 };
        if tok.len() > 9 {
            fields.insert("default".into(), tok.get(9).cloned().unwrap_or_default());
            fields.insert("value".into(), tok.get(9).cloned().unwrap_or_default());
        }
        if tok.len() > q + 2 {
            fields.insert("title".into(), tok[q].clone());
            fields.insert("description".into(), tok[q + 1].clone());
            fields.insert("variable".into(), tok[q + 2].clone());
        }
    }
    UisRecord {
        kind: kind_of(&c).to_string(),
        code: c,
        raw,
        tokens: tok,
        fields,
        children: vec![],
        line_no: no,
    }
}

pub fn parse_uis(text: &str, path: Option<String>, strict: bool) -> Result<KFormsDocument> {
    let mut recs = Vec::new();
    let mut roots: Vec<UisRecord> = Vec::new();
    let mut stack: Vec<UisRecord> = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let no = i + 1;
        if line.trim().is_empty() {
            continue;
        }
        let r = parse_record(line, no);
        recs.push(r.clone());
        if r.kind == "comment" || r.kind == "metadata" {
            continue;
        }
        if r.code == "E" {
            if let Some(done) = stack.pop() {
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(done);
                } else {
                    roots.push(done);
                }
            } else if strict {
                return Err(CantataError::Uis(format!("line {no}: unmatched -E")));
            }
            continue;
        }
        if is_cont(&r.kind) {
            stack.push(r);
        } else if let Some(parent) = stack.last_mut() {
            parent.children.push(r);
        } else {
            roots.push(r);
        }
    }
    if !stack.is_empty() && strict {
        return Err(CantataError::Uis("unterminated containers".into()));
    }
    Ok(KFormsDocument {
        path,
        records: recs,
        roots,
    })
}

pub fn parse_file(path: impl AsRef<Path>, strict: bool) -> Result<KFormsDocument> {
    let path = path.as_ref();
    let text = std::fs::read_to_string(path)?;
    parse_uis(&text, Some(path.display().to_string()), strict)
}
