#!/usr/bin/env python3
"""Generate deterministic golden outputs from the frozen Python reference."""

from __future__ import annotations

import json
from pathlib import Path

import numpy as np

from khoros_cantata.kdbm_compat import khash
from khoros_cantata.kernel import ExpressionContext, ExpressionEngine
from khoros_cantata.phase21_numeric import conv1d_khoros, khoros_fft, khoros_sine, stats
from khoros_cantata.workspace_runtime import HistoricalWorkspaceParser, NativeOperatorRegistry, parse_command

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "rust" / "parity" / "golden.json"


def arr(a):
    a = np.asarray(a)
    if np.iscomplexobj(a):
        return {"re": a.real.ravel().tolist(), "im": a.imag.ravel().tolist(), "shape": list(a.shape)}
    return {"data": a.astype(float).ravel().tolist(), "shape": list(a.shape)}


def main() -> None:
    x = np.arange(8, dtype=float)
    eng = ExpressionEngine(ExpressionContext())
    parser = HistoricalWorkspaceParser()
    sample = (
        "VariablesBegin:\nVariablesEnd:\nGlyph:DATAMANIP:kabs:1:10:20::\n"
        "#ConnectionBegin\nNodeConnection:1:out:2:in:\n"
    )
    tmp = ROOT / "rust" / "parity" / "_sample.wksp"
    tmp.parent.mkdir(parents=True, exist_ok=True)
    tmp.write_text(sample)
    ws = parser.parse(tmp)
    r = NativeOperatorRegistry()
    golden = {
        "source": "khoros_cantata Python reference",
        "fft_forward_scale1": arr(khoros_fft(x, [0], 0, 1, 0)),
        "fft_roundtrip": arr(khoros_fft(khoros_fft(x, [0], 0, 1, 0), [0], 1, 2, 0)),
        "sine": arr(khoros_sine((8,), [1.0], [1])),
        "conv": arr(conv1d_khoros([1, 2, 3, 4], [1, 10], 0, False)),
        "stats": stats([1, 2, 3, 4]),
        "expr_1_2_3": eng.evaluate("1+2*3"),
        "khash_version": khash(b"Version\0"),
        "khash_x": khash(b"x\0"),
        "parse_glyphs": len(ws.glyphs),
        "parse_connections": len(ws.connections),
        "parse_command_kclip": parse_command("kclip -lc -3.5 -uc 5")[1],
        "kneg_scalar": r.resolve("DATAMANIP", "kneg")({}, {"i": 3})["o"],
        "kadd_scalar": int(r.resolve("DATAMANIP", "kadd")({}, {"i1": 2, "i2": 3})["o"]),
        "kclip_list": r.resolve("DATAMANIP", "kclip")({"lc": 0, "uc": 5}, {"i": [-3, 2, 9]})["o"],
    }
    OUT.write_text(json.dumps(golden, indent=2, default=lambda o: o.tolist() if hasattr(o, "tolist") else o))
    tmp.unlink(missing_ok=True)
    print(f"wrote {OUT}")


if __name__ == "__main__":
    main()
