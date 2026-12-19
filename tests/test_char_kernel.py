"""Characterization tests for khoros_cantata.kernel.

These tests record the current public Python behavior so a clean-room Rust
port can match it. They do not change library source.
"""

from __future__ import annotations

import pytest

from khoros_cantata.kernel import (
    ConditionalNode,
    DataObject,
    EventType,
    ExpressionContext,
    ExpressionEngine,
    LoopNode,
    MemoryTransport,
    Node,
    NodeState,
    Port,
    ProcedureNode,
    Workspace,
    WorkspaceState,
)


def _io_node(ws, nid, inputs=(), outputs=()):
    n = ws.add(Node(nid))
    for name in inputs:
        n.inputs[name] = Port(name, n, "input")
    for name in outputs:
        n.outputs[name] = Port(name, n, "output")
    return n


def test_memory_transport_tokens_are_monotonic_and_delete_is_idempotent():
    t = MemoryTransport()
    assert t.permanent is False
    a = t.put(DataObject(1))
    b = t.put(DataObject(2))
    assert a == "mem:1" and b == "mem:2"
    assert t.get(a).value == 1
    t.delete(a)
    t.delete(a)
    with pytest.raises(KeyError):
        t.get(a)
    assert t.get(b).value == 2


def test_port_publish_propagates_to_connected_input_and_emits_dav():
    ws = Workspace()
    src = _io_node(ws, "src", outputs=("o",))
    dst = _io_node(ws, "dst", inputs=("i",))
    ws.connect(src.outputs["o"], dst.inputs["i"])
    src.outputs["o"].publish(DataObject(7))
    assert dst.inputs["i"].dav is True
    assert dst.inputs["i"].consume() == 7
    assert any(e.type is EventType.DAV for e in ws.events)


def test_port_consume_requires_dav():
    p = Port("i", Node("z"), "input")
    with pytest.raises(RuntimeError, match="data unavailable"):
        p.consume()


def test_connect_rejects_already_connected_input():
    ws = Workspace()
    a = _io_node(ws, "a", outputs=("o",))
    b = _io_node(ws, "b", inputs=("i",))
    ws.connect(a.outputs["o"], b.inputs["i"])
    with pytest.raises(ValueError, match="already connected"):
        ws.connect(a.outputs["o"], b.inputs["i"])


def test_linear_workspace_runs_and_completes():
    ws = Workspace()
    src = _io_node(ws, "src", outputs=("o",))
    dst = _io_node(ws, "dst", inputs=("i",))

    def run_src(n):
        n.outputs["o"].publish(DataObject(42))

    def run_dst(n):
        n.context["got"] = n.inputs["i"].consume()

    src.executor = run_src
    dst.executor = run_dst
    ws.connect(src.outputs["o"], dst.inputs["i"])
    assert ws.run() is True
    assert ws.state is WorkspaceState.COMPLETE
    assert dst.context["got"] == 42
    types = [e.type for e in ws.events]
    assert EventType.START in types and EventType.COMPLETE in types


def test_workspace_stalls_when_input_never_arrives():
    ws = Workspace()
    n = _io_node(ws, "a", inputs=("i",))
    assert ws.run() is False
    assert ws.state is WorkspaceState.ERROR
    assert "stalled" in str(ws.error)
    assert n.modified is True


def test_node_error_marks_workspace_error():
    ws = Workspace()
    n = ws.add(Node("boom"))

    def fail(_n):
        raise ValueError("nope")

    n.executor = fail
    assert ws.run() is False
    assert ws.state is WorkspaceState.ERROR
    assert n.state is NodeState.ERROR
    assert isinstance(n.error, ValueError)


def test_ready_requires_stopped_modified_and_all_inputs_dav():
    ws = Workspace()
    n = _io_node(ws, "n", inputs=("i",))
    assert n.ready() is False
    n.inputs["i"].dav = True
    n.inputs["i"].data = DataObject(1)
    assert n.ready() is True
    n.modified = False
    assert n.ready() is False


def test_reset_clears_ports_and_expression_context():
    ws = Workspace()
    n = _io_node(ws, "n", outputs=("o",))
    n.outputs["o"].publish(DataObject(1))
    ws.expression_context.set("x", 3)
    ws.reset()
    assert n.outputs["o"].dav is False
    assert n.modified is True
    assert ws.state is WorkspaceState.IDLE
    with pytest.raises(NameError):
        ws.expression_context.get("x")


def test_procedure_node_runs_child_workspace():
    child = Workspace()
    c = child.add(Node("c"))
    c.executor = lambda n: n.context.update(ran=True)
    parent = Workspace()
    parent.add(ProcedureNode("p", child))
    assert parent.run() is True
    assert child.nodes["c"].context["ran"] is True
    assert any(e.type is EventType.CHILD_COMPLETE for e in parent.events)


def test_conditional_node_publishes_branch_availability_without_data():
    ws = Workspace()
    cn = ConditionalNode("if", lambda n: True)
    for name in ("true", "false", "other"):
        cn.outputs[name] = Port(name, cn, "output")
    ws.add(cn)
    assert ws.run() is True
    assert cn.context["branch"] is True
    assert cn.outputs["true"].dav is True
    assert cn.outputs["false"].dav is False
    assert cn.outputs["other"].dav is True
    assert cn.outputs["true"].data is None


def test_conditional_false_branch():
    ws = Workspace()
    cn = ConditionalNode("if", lambda n: False)
    cn.outputs["yes"] = Port("yes", cn, "output")
    cn.outputs["no"] = Port("no", cn, "output")
    ws.add(cn)
    assert ws.run() is True
    assert cn.outputs["yes"].dav is False
    assert cn.outputs["no"].dav is True


def test_loop_node_counts_iterations_and_resets_child():
    child = Workspace()
    child.add(Node("x"))
    loop = LoopNode("L", child, condition=lambda c: True, count=3)
    ws = Workspace()
    ws.add(loop)
    assert ws.run() is True
    assert loop.context["iterations"] == 3


def test_loop_stops_when_condition_is_false():
    child = Workspace()
    child.add(Node("x"))
    loop = LoopNode("L", child, condition=lambda c: c["iteration"] < 2, count=None)
    ws = Workspace()
    ws.add(loop)
    assert ws.run() is True
    assert loop.context["iterations"] == 2


def test_expression_engine_arithmetic_logic_and_assignment():
    ctx = ExpressionContext()
    eng = ExpressionEngine(ctx)
    assert eng.evaluate("1+2*3") == 7
    assert eng.evaluate("(1+2)*3") == 9
    assert eng.evaluate("a=4") == 4
    assert eng.evaluate("a+1") == 5
    assert eng.evaluate("1==1") is True
    assert eng.evaluate("1!=2") is True
    assert eng.evaluate("3<4") is True
    assert eng.evaluate("!0") is True
    assert eng.evaluate("-5") == -5
    assert eng.evaluate("1&&0") is False
    assert eng.evaluate("1||0") is True
    assert eng.evaluate("10%3") == 1
    assert eng.evaluate("2.5+1") == 3.5
    assert eng.evaluate("") is None


def test_expression_engine_nested_scope_and_errors():
    parent = ExpressionContext()
    parent.set("g", 10)
    child = ExpressionContext(parent)
    eng = ExpressionEngine(child)
    assert eng.evaluate("g+1") == 11
    with pytest.raises(NameError):
        eng.evaluate("missing")
    with pytest.raises(SyntaxError, match="trailing"):
        eng.evaluate("1 2")
    with pytest.raises(SyntaxError, match="unsupported"):
        eng.evaluate("1 @ 2")
    with pytest.raises(SyntaxError, match="trailing"):
        eng.evaluate("1=2")


def test_workspace_check_reports_ready_map():
    ws = Workspace()
    n = ws.add(Node("solo"))
    ready = ws.check()
    assert ready["solo"] is True
    n.modified = False
    assert ws.check()["solo"] is False


def test_cleanup_drops_temporary_transport_tokens():
    ws = Workspace()
    a = _io_node(ws, "a", outputs=("o",))
    b = _io_node(ws, "b", inputs=("i",))
    conn = ws.connect(a.outputs["o"], b.inputs["i"])
    token = conn.token
    assert token is not None
    ws.cleanup()
    assert conn.token is None
    with pytest.raises(KeyError):
        ws.transport.get(token)


def test_run_while_already_running_returns_false():
    ws = Workspace()
    ws.state = WorkspaceState.RUNNING
    assert ws.run() is False
