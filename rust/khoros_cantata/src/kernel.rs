use crate::error::{CantataError, Result};
use crate::value::Value;
use regex::Regex;
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeState {
    Stopped,
    Scheduled,
    Running,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkspaceState {
    Idle,
    Running,
    Stopping,
    Complete,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventType {
    Dav,
    Start,
    Complete,
    Error,
    Stop,
    ChildComplete,
}

#[derive(Clone, Debug)]
pub struct Event {
    pub typ: EventType,
    pub node_id: Option<String>,
    pub port_id: Option<String>,
    pub payload: Option<Value>,
}

#[derive(Clone, Debug)]
pub struct DataObject {
    pub value: Value,
    pub temporary: bool,
    pub protected: bool,
    pub modified: bool,
}

impl DataObject {
    pub fn new(value: Value) -> Self {
        Self {
            value,
            temporary: true,
            protected: false,
            modified: false,
        }
    }
}

impl Default for DataObject {
    fn default() -> Self {
        Self::new(Value::Null)
    }
}

#[derive(Clone, Default)]
pub struct MemoryTransport {
    data: HashMap<String, DataObject>,
    n: u64,
}

impl MemoryTransport {
    pub fn permanent(&self) -> bool {
        false
    }
    pub fn put(&mut self, data: DataObject) -> String {
        self.n += 1;
        let token = format!("mem:{}", self.n);
        self.data.insert(token.clone(), data);
        token
    }
    pub fn get(&self, token: &str) -> Result<DataObject> {
        self.data
            .get(token)
            .cloned()
            .ok_or_else(|| CantataError::msg(format!("KeyError: {token}")))
    }
    pub fn delete(&mut self, token: &str) {
        self.data.remove(token);
    }
}

#[derive(Clone, Debug)]
pub struct Connection {
    pub output_node: String,
    pub output_port: String,
    pub input_node: String,
    pub input_port: String,
    pub token: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Port {
    pub id: String,
    pub node_id: String,
    pub direction: String,
    pub dav: bool,
    pub data: Option<DataObject>,
    pub connection: Option<usize>,
}

impl Port {
    pub fn new(id: impl Into<String>, node_id: impl Into<String>, direction: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            node_id: node_id.into(),
            direction: direction.into(),
            dav: false,
            data: None,
            connection: None,
        }
    }
    pub fn consume(&self) -> Result<Value> {
        if !self.dav || self.data.is_none() {
            return Err(CantataError::DataUnavailable(self.id.clone()));
        }
        Ok(self.data.as_ref().unwrap().value.clone())
    }
}

pub type NodeExecutor = fn(&mut Workspace, &str) -> Result<()>;
pub type Predicate = fn(&Workspace, &str) -> Result<bool>;
pub type LoopCond = fn(&HashMap<String, Value>) -> bool;

#[derive(Clone)]
pub enum NodeKind {
    Plain,
    Procedure { child: Box<Workspace> },
    Conditional { predicate: Predicate },
    Loop {
        child: Box<Workspace>,
        condition: LoopCond,
        count: Option<usize>,
    },
}

#[derive(Clone)]
pub struct Node {
    pub id: String,
    pub inputs: HashMap<String, Port>,
    pub outputs: HashMap<String, Port>,
    pub state: NodeState,
    pub modified: bool,
    pub error: Option<String>,
    pub executor: Option<NodeExecutor>,
    pub context: HashMap<String, Value>,
    pub kind: NodeKind,
}

impl Node {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            inputs: HashMap::new(),
            outputs: HashMap::new(),
            state: NodeState::Stopped,
            modified: true,
            error: None,
            executor: None,
            context: HashMap::new(),
            kind: NodeKind::Plain,
        }
    }

    pub fn ready(&self, ws: &Workspace) -> bool {
        if self.state != NodeState::Stopped || !self.modified {
            return false;
        }
        if self.inputs.values().any(|p| !p.dav) {
            return false;
        }
        for p in self.inputs.values() {
            if let Some(ci) = p.connection {
                let conn = &ws.connections[ci];
                if let Some(src) = ws.nodes.get(&conn.output_node) {
                    if src.state == NodeState::Running || src.modified {
                        return false;
                    }
                }
            }
        }
        true
    }
}

#[derive(Clone, Default)]
pub struct ExpressionContext {
    pub values: HashMap<String, Value>,
    pub parent: Option<Box<ExpressionContext>>,
}

impl ExpressionContext {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with_parent(parent: ExpressionContext) -> Self {
        Self {
            values: HashMap::new(),
            parent: Some(Box::new(parent)),
        }
    }
    pub fn get(&self, name: &str) -> Result<Value> {
        if let Some(v) = self.values.get(name) {
            return Ok(v.clone());
        }
        if let Some(p) = &self.parent {
            return p.get(name);
        }
        Err(CantataError::Name(name.to_string()))
    }
    pub fn set(&mut self, name: impl Into<String>, value: Value) -> Value {
        let name = name.into();
        self.values.insert(name, value.clone());
        value
    }
}

pub struct ExpressionEngine {
    pub ctx: ExpressionContext,
}

impl ExpressionEngine {
    pub fn new(ctx: ExpressionContext) -> Self {
        Self { ctx }
    }

    pub fn evaluate(&mut self, text: &str) -> Result<Value> {
        let token_re = Regex::new(r"\s*(?:(\d+(?:\.\d+)?)|([A-Za-z_]\w*)|(==|!=|<=|>=|&&|\|\||[()+\-*/%<>!=]))").unwrap();
        let mut toks = Vec::new();
        let mut pos = 0;
        let bytes_len = text.len();
        while pos < bytes_len {
            if let Some(m) = token_re.captures(&text[pos..]) {
                let whole = m.get(0).unwrap();
                if whole.start() != 0 {
                    return Err(CantataError::Syntax(format!(
                        "unsupported expression near {:?}",
                        &text[pos..]
                    )));
                }
                let tok = (1..=3)
                    .find_map(|i| m.get(i).map(|g| g.as_str().to_string()))
                    .unwrap();
                toks.push(tok);
                pos += whole.end();
            } else {
                if text[pos..].chars().all(|c| c.is_whitespace()) {
                    break;
                }
                return Err(CantataError::Syntax(format!(
                    "unsupported expression near {:?}",
                    &text[pos..]
                )));
            }
        }
        if toks.is_empty() {
            return Ok(Value::Null);
        }
        if toks.len() >= 3 && toks[1] == "=" && is_ident(&toks[0]) {
            let v = parse_expr(&toks[2..], &self.ctx)?;
            return Ok(self.ctx.set(toks[0].clone(), v));
        }
        parse_expr(&toks, &self.ctx)
    }
}

fn is_ident(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => chars.all(|c| c.is_ascii_alphanumeric() || c == '_'),
        _ => false,
    }
}

fn prec(op: &str) -> Option<i32> {
    Some(match op {
        "||" => 1,
        "&&" => 2,
        "==" | "!=" => 3,
        "<" | ">" | "<=" | ">=" => 4,
        "+" | "-" => 5,
        "*" | "/" | "%" => 6,
        _ => return None,
    })
}

fn parse_expr(toks: &[String], ctx: &ExpressionContext) -> Result<Value> {
    let mut i = 0;
    let v = expr(toks, &mut i, 0, ctx)?;
    if i != toks.len() {
        return Err(CantataError::Syntax("trailing tokens".into()));
    }
    Ok(v)
}

fn primary(toks: &[String], i: &mut usize, ctx: &ExpressionContext) -> Result<Value> {
    if *i >= toks.len() {
        return Err(CantataError::Syntax("unexpected end of expression".into()));
    }
    let t = toks[*i].clone();
    *i += 1;
    if t == "(" {
        let v = expr(toks, i, 0, ctx)?;
        if *i >= toks.len() || toks[*i] != ")" {
            return Err(CantataError::Syntax("missing )".into()));
        }
        *i += 1;
        return Ok(v);
    }
    if t == "!" {
        let v = primary(toks, i, ctx)?;
        return Ok(Value::Bool(!v.truthy()));
    }
    if t == "-" {
        let v = primary(toks, i, ctx)?;
        return Ok(match v {
            Value::I64(n) => Value::I64(-n),
            other => Value::F64(-other.as_f64().unwrap_or(0.0)),
        });
    }
    if t.chars().all(|c| c.is_ascii_digit() || c == '.') && t.chars().any(|c| c.is_ascii_digit()) {
        if t.contains('.') {
            return Ok(Value::F64(t.parse().unwrap_or(0.0)));
        }
        return Ok(Value::I64(t.parse().unwrap_or(0)));
    }
    ctx.get(&t)
}

fn expr(toks: &[String], i: &mut usize, minp: i32, ctx: &ExpressionContext) -> Result<Value> {
    let mut left = primary(toks, i, ctx)?;
    while *i < toks.len() {
        let op = toks[*i].clone();
        let Some(p) = prec(&op) else { break };
        if p < minp {
            break;
        }
        *i += 1;
        let right = expr(toks, i, p + 1, ctx)?;
        left = apply_op(&op, left, right)?;
    }
    Ok(left)
}

fn apply_op(op: &str, left: Value, right: Value) -> Result<Value> {
    let lf = left.as_f64().unwrap_or(0.0);
    let rf = right.as_f64().unwrap_or(0.0);
    Ok(match op {
        "||" => Value::Bool(left.truthy() || right.truthy()),
        "&&" => Value::Bool(left.truthy() && right.truthy()),
        "==" => Value::Bool(values_eq(&left, &right)),
        "!=" => Value::Bool(!values_eq(&left, &right)),
        "<" => Value::Bool(lf < rf),
        ">" => Value::Bool(lf > rf),
        "<=" => Value::Bool(lf <= rf),
        ">=" => Value::Bool(lf >= rf),
        "+" => numeric_bin(&left, &right, lf + rf, |a, b| a + b),
        "-" => numeric_bin(&left, &right, lf - rf, |a, b| a - b),
        "*" => numeric_bin(&left, &right, lf * rf, |a, b| a * b),
        "/" => Value::F64(lf / rf),
        "%" => numeric_bin(&left, &right, lf % rf, |a, b| a % b),
        _ => return Err(CantataError::Syntax(format!("unknown op {op}"))),
    })
}

fn numeric_bin(left: &Value, right: &Value, f: f64, iop: fn(i64, i64) -> i64) -> Value {
    match (left, right) {
        (Value::I64(a), Value::I64(b)) => Value::I64(iop(*a, *b)),
        _ => Value::F64(f),
    }
}

fn values_eq(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}

#[derive(Clone)]
pub struct Workspace {
    pub nodes: HashMap<String, Node>,
    pub connections: Vec<Connection>,
    pub frontier: VecDeque<String>,
    pub events: VecDeque<Event>,
    pub transport: MemoryTransport,
    pub state: WorkspaceState,
    pub error: Option<String>,
    pub expression_context: ExpressionContext,
    stopped: bool,
}

impl Default for Workspace {
    fn default() -> Self {
        Self::new()
    }
}

impl Workspace {
    pub fn new() -> Self {
        Self {
            nodes: HashMap::new(),
            connections: Vec::new(),
            frontier: VecDeque::new(),
            events: VecDeque::new(),
            transport: MemoryTransport::default(),
            state: WorkspaceState::Idle,
            error: None,
            expression_context: ExpressionContext::new(),
            stopped: false,
        }
    }

    pub fn add(&mut self, node: Node) -> String {
        let id = node.id.clone();
        self.nodes.insert(id.clone(), node);
        id
    }

    pub fn connect(&mut self, out_node: &str, out_port: &str, in_node: &str, in_port: &str) -> Result<usize> {
        if let Some(inp) = self.nodes.get(in_node).and_then(|n| n.inputs.get(in_port)) {
            if inp.connection.is_some() {
                return Err(CantataError::AlreadyConnected(in_port.to_string()));
            }
        }
        let token = self.transport.put(DataObject::default());
        let idx = self.connections.len();
        self.connections.push(Connection {
            output_node: out_node.to_string(),
            output_port: out_port.to_string(),
            input_node: in_node.to_string(),
            input_port: in_port.to_string(),
            token: Some(token),
        });
        if let Some(n) = self.nodes.get_mut(out_node) {
            n.outputs
                .entry(out_port.to_string())
                .or_insert_with(|| Port::new(out_port, out_node, "output"))
                .connection = Some(idx);
        }
        if let Some(n) = self.nodes.get_mut(in_node) {
            n.inputs
                .entry(in_port.to_string())
                .or_insert_with(|| Port::new(in_port, in_node, "input"))
                .connection = Some(idx);
        }
        Ok(idx)
    }

    pub fn publish(&mut self, node_id: &str, port_id: &str, data: DataObject) {
        if let Some(n) = self.nodes.get_mut(node_id) {
            if let Some(p) = n.outputs.get_mut(port_id) {
                p.data = Some(data.clone());
                p.dav = true;
            }
        }
        let conn_idx = self
            .nodes
            .get(node_id)
            .and_then(|n| n.outputs.get(port_id))
            .and_then(|p| p.connection);
        if let Some(ci) = conn_idx {
            let (in_node, in_port) = {
                let c = &self.connections[ci];
                (c.input_node.clone(), c.input_port.clone())
            };
            if let Some(n) = self.nodes.get_mut(&in_node) {
                if let Some(p) = n.inputs.get_mut(&in_port) {
                    p.data = Some(data);
                    p.dav = true;
                }
            }
            self.events.push_back(Event {
                typ: EventType::Dav,
                node_id: Some(node_id.to_string()),
                port_id: Some(port_id.to_string()),
                payload: Some(Value::Str(in_port)),
            });
        }
    }

    fn schedule(&mut self, node_id: &str) {
        if let Some(n) = self.nodes.get_mut(node_id) {
            if n.state == NodeState::Stopped && n.modified && !self.frontier.iter().any(|id| id == node_id) {
                n.state = NodeState::Scheduled;
                self.frontier.push_back(node_id.to_string());
            }
        }
    }

    fn request_dispatch(&mut self) {
        let ids: Vec<String> = self.nodes.keys().cloned().collect();
        for id in ids {
            let ready = self.nodes.get(&id).map(|n| n.ready(self)).unwrap_or(false);
            if ready {
                self.schedule(&id);
            }
        }
    }

    fn execute_node(&mut self, node_id: &str) -> Result<()> {
        let kind = self.nodes.get(node_id).map(|n| n.kind.clone()).unwrap();
        match kind {
            NodeKind::Plain => self.execute_plain(node_id),
            NodeKind::Procedure { mut child } => {
                self.set_running(node_id, EventType::Start);
                match child.run() {
                    Ok(true) => {
                        if let Some(n) = self.nodes.get_mut(node_id) {
                            n.modified = false;
                            n.state = NodeState::Stopped;
                        }
                        self.nodes.get_mut(node_id).unwrap().kind = NodeKind::Procedure { child };
                        self.events.push_back(Event {
                            typ: EventType::ChildComplete,
                            node_id: Some(node_id.to_string()),
                            port_id: None,
                            payload: None,
                        });
                        Ok(())
                    }
                    Ok(false) | Err(_) => {
                        let msg = child.error.clone().unwrap_or_else(|| format!("child workspace failed: {node_id}"));
                        self.fail_node(node_id, msg.clone());
                        self.nodes.get_mut(node_id).unwrap().kind = NodeKind::Procedure { child };
                        Err(CantataError::msg(msg))
                    }
                }
            }
            NodeKind::Conditional { predicate } => {
                if let Some(n) = self.nodes.get_mut(node_id) {
                    n.state = NodeState::Running;
                }
                match predicate(self, node_id) {
                    Ok(chosen) => {
                        if let Some(n) = self.nodes.get_mut(node_id) {
                            n.context.insert("branch".into(), Value::Bool(chosen));
                            n.modified = false;
                            n.state = NodeState::Stopped;
                            for (name, p) in n.outputs.iter_mut() {
                                p.dav = if matches!(name.as_str(), "true" | "yes" | "then") {
                                    chosen
                                } else if matches!(name.as_str(), "false" | "no" | "else") {
                                    !chosen
                                } else {
                                    true
                                };
                            }
                        }
                        self.events.push_back(Event {
                            typ: EventType::Complete,
                            node_id: Some(node_id.to_string()),
                            port_id: None,
                            payload: Some(Value::Bool(chosen)),
                        });
                        Ok(())
                    }
                    Err(e) => {
                        self.fail_node(node_id, e.to_string());
                        Err(e)
                    }
                }
            }
            NodeKind::Loop {
                mut child,
                condition,
                count,
            } => {
                if let Some(n) = self.nodes.get_mut(node_id) {
                    n.state = NodeState::Running;
                }
                let mut i = 0usize;
                loop {
                    let mut ctx = self.nodes.get(node_id).unwrap().context.clone();
                    ctx.insert("iteration".into(), Value::I64(i as i64));
                    let under = count.map(|c| i < c).unwrap_or(true);
                    if !(under && condition(&ctx)) {
                        break;
                    }
                    child.reset();
                    match child.run() {
                        Ok(true) => i += 1,
                        _ => {
                            let msg = child
                                .error
                                .clone()
                                .unwrap_or_else(|| format!("loop child failed: {node_id}"));
                            self.fail_node(node_id, msg.clone());
                            self.nodes.get_mut(node_id).unwrap().kind = NodeKind::Loop { child, condition, count };
                            return Err(CantataError::msg(msg));
                        }
                    }
                }
                if let Some(n) = self.nodes.get_mut(node_id) {
                    n.context.insert("iterations".into(), Value::I64(i as i64));
                    n.modified = false;
                    n.state = NodeState::Stopped;
                    n.kind = NodeKind::Loop { child, condition, count };
                }
                self.events.push_back(Event {
                    typ: EventType::ChildComplete,
                    node_id: Some(node_id.to_string()),
                    port_id: None,
                    payload: Some(Value::I64(i as i64)),
                });
                Ok(())
            }
        }
    }

    fn execute_plain(&mut self, node_id: &str) -> Result<()> {
        self.set_running(node_id, EventType::Start);
        let executor = self.nodes.get(node_id).and_then(|n| n.executor);
        let result = if let Some(exec) = executor {
            exec(self, node_id)
        } else {
            Ok(())
        };
        match result {
            Ok(()) => {
                if let Some(n) = self.nodes.get_mut(node_id) {
                    n.modified = false;
                    n.state = NodeState::Stopped;
                }
                self.events.push_back(Event {
                    typ: EventType::Complete,
                    node_id: Some(node_id.to_string()),
                    port_id: None,
                    payload: None,
                });
                Ok(())
            }
            Err(e) => {
                self.fail_node(node_id, e.to_string());
                Err(e)
            }
        }
    }

    fn set_running(&mut self, node_id: &str, typ: EventType) {
        if let Some(n) = self.nodes.get_mut(node_id) {
            n.state = NodeState::Running;
        }
        self.events.push_back(Event {
            typ,
            node_id: Some(node_id.to_string()),
            port_id: None,
            payload: None,
        });
    }

    fn fail_node(&mut self, node_id: &str, msg: String) {
        if let Some(n) = self.nodes.get_mut(node_id) {
            n.error = Some(msg.clone());
            n.modified = true;
            n.state = NodeState::Error;
        }
        self.events.push_back(Event {
            typ: EventType::Error,
            node_id: Some(node_id.to_string()),
            port_id: None,
            payload: Some(Value::Str(msg)),
        });
    }

    fn dispatch(&mut self) {
        self.request_dispatch();
        while !self.frontier.is_empty() && self.state == WorkspaceState::Running && !self.stopped {
            let node_id = self.frontier.pop_front().unwrap();
            let scheduled = self
                .nodes
                .get(&node_id)
                .map(|n| n.state == NodeState::Scheduled)
                .unwrap_or(false);
            if !scheduled {
                continue;
            }
            if let Err(e) = self.execute_node(&node_id) {
                self.error = Some(e.to_string());
                self.state = WorkspaceState::Error;
                return;
            }
            self.request_dispatch();
        }
    }

    pub fn run(&mut self) -> Result<bool> {
        if self.state == WorkspaceState::Running {
            return Ok(false);
        }
        self.error = None;
        self.stopped = false;
        self.state = WorkspaceState::Running;
        self.dispatch();
        if self.state == WorkspaceState::Running {
            let unresolved: Vec<String> = self
                .nodes
                .values()
                .filter(|n| n.modified && n.state != NodeState::Error)
                .map(|n| n.id.clone())
                .collect();
            if !unresolved.is_empty() {
                self.error = Some(format!("workspace stalled; unresolved nodes: {unresolved:?}"));
                self.state = WorkspaceState::Error;
            } else {
                self.state = WorkspaceState::Complete;
            }
        }
        Ok(self.state == WorkspaceState::Complete)
    }

    pub fn check(&self) -> HashMap<String, bool> {
        self.nodes.iter().map(|(id, n)| (id.clone(), n.ready(self))).collect()
    }

    pub fn reset(&mut self) {
        self.frontier.clear();
        self.events.clear();
        self.error = None;
        self.state = WorkspaceState::Idle;
        self.stopped = false;
        for n in self.nodes.values_mut() {
            n.state = NodeState::Stopped;
            n.error = None;
            n.modified = true;
            for p in n.inputs.values_mut().chain(n.outputs.values_mut()) {
                p.dav = false;
                p.data = None;
            }
            match &mut n.kind {
                NodeKind::Procedure { child } | NodeKind::Loop { child, .. } => child.reset(),
                _ => {}
            }
        }
        self.expression_context.values.clear();
    }

    pub fn stop(&mut self) {
        self.stopped = true;
        self.state = WorkspaceState::Stopping;
        self.frontier.clear();
        for n in self.nodes.values_mut() {
            n.state = NodeState::Stopped;
            match &mut n.kind {
                NodeKind::Procedure { child } | NodeKind::Loop { child, .. } => child.stop(),
                _ => {}
            }
        }
        self.state = WorkspaceState::Idle;
    }

    pub fn cleanup(&mut self) {
        self.frontier.clear();
        self.events.clear();
        self.expression_context.values.clear();
        let tokens: Vec<Option<String>> = self.connections.iter().map(|c| c.token.clone()).collect();
        for (i, tok) in tokens.into_iter().enumerate() {
            if let Some(t) = tok {
                if !self.transport.permanent() {
                    self.transport.delete(&t);
                }
            }
            self.connections[i].token = None;
        }
    }
}

pub fn procedure_node(id: impl Into<String>, child: Workspace) -> Node {
    let mut n = Node::new(id);
    n.kind = NodeKind::Procedure { child: Box::new(child) };
    n
}

pub fn conditional_node(id: impl Into<String>, predicate: Predicate) -> Node {
    let mut n = Node::new(id);
    n.kind = NodeKind::Conditional { predicate };
    n
}

pub fn loop_node(id: impl Into<String>, child: Workspace, condition: LoopCond, count: Option<usize>) -> Node {
    let mut n = Node::new(id);
    n.kind = NodeKind::Loop {
        child: Box::new(child),
        condition,
        count,
    };
    n
}

pub fn always_true(_ctx: &HashMap<String, Value>) -> bool {
    true
}

pub fn iter_lt_2(ctx: &HashMap<String, Value>) -> bool {
    ctx.get("iteration").and_then(|v| v.as_i64()).unwrap_or(0) < 2
}

pub fn pred_true(_ws: &Workspace, _id: &str) -> Result<bool> {
    Ok(true)
}
pub fn pred_false(_ws: &Workspace, _id: &str) -> Result<bool> {
    Ok(false)
}

#[allow(dead_code)]
fn _keep_hashset() {
    let _s: HashSet<String> = HashSet::new();
}
