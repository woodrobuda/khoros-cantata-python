"""Characterization tests for historical workspace parsing and NativeOperatorRegistry."""

from __future__ import annotations

from pathlib import Path

import numpy as np
import pytest

from khoros_cantata.workspace_runtime import (
    HistoricalWorkspaceParser,
    NativeOperatorRegistry,
    WorkspaceExecutor,
    example_registry,
    parse_command,
)


def _parse(tmp_path: Path, text: str, name: str = "w.wksp"):
    path = tmp_path / name
    path.write_text(text)
    return HistoricalWorkspaceParser().parse(path)


def test_parse_explicit_glyph_and_nodeconnection(tmp_path):
    ws = _parse(
        tmp_path,
        "VariablesBegin:\nVariablesEnd:\nGlyph:DATAMANIP:kabs:1:10:20::\n"
        "#ConnectionBegin\nNodeConnection:1:out:2:in:\n",
    )
    assert len(ws.glyphs) == 1
    g = ws.glyphs[0]
    assert (g.toolbox, g.oname, g.name, g.ident, g.x, g.y) == ("DATAMANIP", "kabs", "kabs", 1, 10, 20)
    assert len(ws.connections) == 1
    c = ws.connections[0]
    assert (c.out_id, c.out_port, c.in_id, c.in_port) == (1, "out", 2, "in")


def test_parse_khoros2_glyph_form_with_empty_label(tmp_path):
    ws = _parse(
        tmp_path,
        "#GlyphBegin\n"
        "Glyph:DATAMANIP:kfft::7:185:225:: -dir 0 -center 1 -scale 1 -w \n"
        "Glyph:DATAMANIP:kmul::55:385:105:: \n"
        "#GlyphEnd\n"
        "NodeConnection:7:o:55:i1:\n",
        "k2.wk",
    )
    assert [(g.oname, g.ident) for g in ws.glyphs] == [("kfft", 7), ("kmul", 55)]
    assert ws.glyphs[0].command.strip() == "-dir 0 -center 1 -scale 1 -w"
    assert [(c.out_id, c.out_port, c.in_id, c.in_port) for c in ws.connections] == [(7, "o", 55, "i1")]


def test_parse_compact_connection_form(tmp_path):
    ws = _parse(tmp_path, "Connection:1:o:2:i:\nGlyph:DATAMANIP:kabs:1:0:0::\n")
    assert [(c.out_id, c.out_port, c.in_id, c.in_port) for c in ws.connections] == [(1, "o", 2, "i")]


def test_parse_glyph_mode_compact_records(tmp_path):
    ws = _parse(tmp_path, "#GlyphBegin\nDATAMANIP:kabs:1:10:20:kabs\n#GlyphEnd\n")
    g = ws.glyphs[0]
    assert (g.toolbox, g.oname, g.ident, g.x, g.y, g.command) == ("DATAMANIP", "kabs", 1, 10, 20, "kabs")


def test_parse_connection_mode_bare_numeric_lines(tmp_path):
    ws = _parse(tmp_path, "#ConnectionBegin\n1:o:2:i:\n#ConnectionEnd\n")
    assert [(c.out_id, c.out_port, c.in_id, c.in_port) for c in ws.connections] == [(1, "o", 2, "i")]


def test_parse_conditional_record(tmp_path):
    ws = _parse(tmp_path, "Conditional:CTRL:kif:if1:1:0:0:: -expr 1\n")
    g = ws.glyphs[0]
    assert (g.toolbox, g.oname, g.name, g.ident) == ("CTRL", "kif", "if1", 1)
    assert "-expr" in g.command


def test_parse_variables_and_annotations(tmp_path):
    ws = _parse(
        tmp_path,
        "VariablesBegin:\nx=3\ny=1.5\nz='hi'\n# comment\nbad\nVariablesEnd:\n"
        "#AnnotationsBegin\nhello\nworld\n#AnnotationsEnd\n"
        "Glyph:DATAMANIP:kabs:1:0:0::\n",
    )
    assert ws.variables == {"x": 3, "y": 1.5, "z": "hi"}
    assert ws.annotations == ["hello", "world"]
    assert len(ws.glyphs) == 1


def test_parse_skips_ordinary_comments(tmp_path):
    ws = _parse(tmp_path, "# a comment\nGlyph:DATAMANIP:kabs:1:0:0::\n")
    assert len(ws.glyphs) == 1


def test_parse_streaming_example_wk():
    path = Path(__file__).resolve().parents[1] / "examples" / "streaming_ema_crossover.wk"
    ws = HistoricalWorkspaceParser().parse(path)
    assert [g.oname for g in ws.glyphs] == [
        "kinput",
        "kema",
        "kema",
        "kcross",
        "koutput",
        "koutput",
        "koutput",
    ]
    assert len(ws.connections) == 7
    assert ws.connections[0].out_port == "o"


def test_parse_command_options_and_program_name():
    assert parse_command("") == ([], {})
    assert parse_command("kclip -lc -3.5 -uc 5") == (["kclip"], {"lc": -3.5, "uc": 5})
    prog, params = parse_command("/usr/bin/kfft -dir 0 -w")
    assert prog == ["kfft"]
    assert params == {"dir": 0, "w": True}
    assert parse_command("kiir -family 'butter'")[1] == {"family": "butter"}
    assert parse_command("op -x -1.2e-3")[1]["x"] == pytest.approx(-0.0012)


def test_registry_unary_defaults_preserve_scalar_vs_array():
    r = NativeOperatorRegistry()
    assert r.resolve("DATAMANIP", "kneg")({}, {"i": 3})["o"] == -3
    assert np.array_equal(r.resolve("DATAMANIP", "kneg")({}, {"i": [1, -2]})["o"], [-1, 2])
    assert np.allclose(r.resolve("DATAMANIP", "ksqrt")({}, {"i": np.array([4.0, 9.0])})["o"], [2, 3])
    assert np.array_equal(r.resolve("DATAMANIP", "kfloor")({}, {"i": [1.5, -1.5]})["o"], [1, -2])
    assert np.array_equal(r.resolve("DATAMANIP", "ktruncate")({}, {"i": [1.9, -1.9]})["o"], [1, -1])
    assert np.array_equal(r.resolve("DATAMANIP", "kbitnot")({}, {"i": [0]})["o"], [-1])
    assert np.allclose(r.resolve("DATAMANIP", "krecip")({}, {"i": [2.0, 4.0]})["o"], [0.5, 0.25])


def test_registry_binary_and_clip_and_identity():
    r = NativeOperatorRegistry()
    assert r.resolve("DATAMANIP", "kadd")({}, {"i1": 2, "i2": 3})["o"] == 5
    assert np.array_equal(r.resolve("DATAMANIP", "kadd")({}, {"i1": [1, 2], "i2": 10})["o"], [11, 12])
    assert r.resolve("DATAMANIP", "kclip")({"lc": 0, "uc": 5}, {"i": [-3, 2, 9]})["o"] == [0, 2, 5]
    assert r.resolve("DATAMANIP", "kclip")({"lc": 0}, {"i": -1})["o"] == 0
    with pytest.raises(ValueError, match="lower bound"):
        r.resolve("DATAMANIP", "kclip")({"lc": 5, "uc": 1}, {"i": 0})
    assert r.resolve("*", "identity")({}, {"i": 7})["o"] == 7
    assert r.resolve("DATAMANIP", "kmegaclip")({}, {"i": [1, 2]})["o"] == [1, 2]
    mag = r.resolve("DATAMANIP", "kcmplx2real")({"logmag1": True}, {"i": np.array([3 + 4j])})["om"]
    assert mag[0] == 5


def test_registry_star_lookup_and_missing():
    r = NativeOperatorRegistry()
    assert r.resolve("*", "kfft") is not None
    assert r.resolve("NOPE", "nope") is None
    r.register("CUSTOM", "twice", lambda p, i: {"o": i["i"] * 2})
    assert r.resolve("CUSTOM", "twice")({}, {"i": 4})["o"] == 8


def test_example_registry_sampledata_and_envision():
    r = example_registry()
    assert r.resolve("SAMPLEDATA", "signals")({}, {})["signal"] == [0.0, 1.0, 0.0, -1.0]
    assert r.resolve("SAMPLEDATA", "images")({}, {})["image"][0] == 0
    assert r.resolve("ENVISION", "putimage")({}, {}) == {}


def test_executor_runs_fanout_workspace(tmp_path):
    path = tmp_path / "fan.wksp"
    path.write_text(
        "Glyph:SAMPLEDATA:signals:1:0:0::\n"
        "Glyph:DATAMANIP:kneg:2:0:0::\n"
        "Glyph:DATAMANIP:kabs:3:0:0::\n"
        "NodeConnection:1:signal:2:i:\n"
        "NodeConnection:1:signal:3:i:\n"
    )
    hws = HistoricalWorkspaceParser().parse(path)
    ws = WorkspaceExecutor(example_registry()).execute(hws)
    assert np.array_equal(ws.nodes["2"].outputs["o"].data.value, [-0.0, -1.0, -0.0, 1.0])
    assert np.array_equal(ws.nodes["3"].outputs["o"].data.value, [0.0, 1.0, 0.0, 1.0])


def test_executor_missing_operator_raises(tmp_path):
    path = tmp_path / "miss.wksp"
    path.write_text("Glyph:DATAMANIP:not_an_op:1:0:0::\n")
    hws = HistoricalWorkspaceParser().parse(path)
    with pytest.raises(RuntimeError, match="no native operator"):
        WorkspaceExecutor(NativeOperatorRegistry()).execute(hws)


def test_restore_copies_workspace_variables(tmp_path):
    path = tmp_path / "vars.wksp"
    path.write_text("VariablesBegin:\ngain=2\nVariablesEnd:\nGlyph:DATAMANIP:kabs:1:0:0::\n")
    hws = HistoricalWorkspaceParser().parse(path)
    ws = WorkspaceExecutor().restore(hws)
    assert ws.expression_context.get("gain") == 2
    assert ws.nodes["1"].context["oname"] == "kabs"
