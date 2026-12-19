"""Characterization tests for khoros_cantata.cli."""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path


def _cli(*args, env=None):
    merged = {"KHOROS_SOURCE_ROOT": "/nonexistent-khoros-corpus", "PATH": ""}
    if env:
        merged.update(env)
    return subprocess.run(
        [sys.executable, "-m", "khoros_cantata.cli", *args],
        capture_output=True,
        text=True,
        env=merged,
    )


def test_cli_help_lists_subcommands():
    proc = subprocess.run(
        [sys.executable, "-m", "khoros_cantata.cli", "-h"],
        capture_output=True,
        text=True,
    )
    assert proc.returncode == 0
    for name in ("inspect", "run", "check", "inventory"):
        assert name in proc.stdout


def test_cli_inspect_prints_glyph_summary(tmp_path):
    path = tmp_path / "sample.wksp"
    path.write_text("Glyph:DATAMANIP:kabs:1:10:20::\nNodeConnection:1:out:2:in:\n")
    proc = _cli("inspect", str(path))
    assert proc.returncode == 0, proc.stderr
    assert "Glyphs: 1" in proc.stdout
    assert "Connections: 1" in proc.stdout
    assert "DATAMANIP:kabs" in proc.stdout


def test_cli_run_executes_supported_workspace(tmp_path):
    path = tmp_path / "run.wksp"
    path.write_text(
        "Glyph:SAMPLEDATA:signals:1:0:0::\n"
        "Glyph:DATAMANIP:kneg:2:0:0::\n"
        "NodeConnection:1:signal:2:i:\n"
    )
    proc = _cli("run", str(path))
    assert proc.returncode == 0, proc.stderr
    assert "Workspace completed" in proc.stdout
    assert "Nodes: 2" in proc.stdout


def test_cli_check_and_inventory_degrade_without_corpus():
    check = _cli("check")
    assert check.returncode == 0, check.stderr
    payload = json.loads(check.stdout.split("note:")[0])
    assert isinstance(payload, list) and payload
    inv = _cli("inventory")
    assert inv.returncode == 0, inv.stderr
    assert "historical corpus not found" in inv.stdout
    assert '"available": false' in inv.stdout.lower() or '"available": False' in inv.stdout


def test_cli_missing_workspace_is_nonzero(tmp_path):
    missing = tmp_path / "nope.wksp"
    proc = _cli("inspect", str(missing))
    assert proc.returncode != 0
