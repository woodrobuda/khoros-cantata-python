#!/usr/bin/env python3
"""Cross-language differential parity harness.

Usage:
  python tools/parity_check.py          # regenerate golden and compare
  python tools/parity_check.py --check  # CI mode: compare Rust dump to frozen golden
"""

from __future__ import annotations

import argparse
import json
import math
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
GOLDEN = ROOT / "rust" / "parity" / "golden.json"
COMMIT_FILE = ROOT / "rust" / "parity" / "SOURCE_COMMIT"
PYTHON_LIB = ["khoros_cantata"]


def frozen_commit() -> str:
    return COMMIT_FILE.read_text().strip().splitlines()[0].strip()


def verify_python_lib_frozen() -> None:
    sha = frozen_commit()
    proc = subprocess.run(
        ["git", "diff", "--quiet", sha, "HEAD", "--", *PYTHON_LIB],
        cwd=ROOT,
    )
    if proc.returncode != 0:
        raise SystemExit(f"Python library paths differ from frozen source_commit {sha}")


def rust_dump() -> dict:
    proc = subprocess.run(
        ["cargo", "run", "--quiet", "--manifest-path", str(ROOT / "rust" / "Cargo.toml"), "--bin", "parity-dump"],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    if proc.returncode != 0:
        sys.stderr.write(proc.stderr)
        raise SystemExit("parity-dump failed")
    return json.loads(proc.stdout)


def close(a, b, tol=1e-9) -> bool:
    if isinstance(a, float) or isinstance(b, float):
        return math.isclose(float(a), float(b), rel_tol=tol, abs_tol=tol)
    if isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        return all(close(x, y, tol) for x, y in zip(a, b))
    if isinstance(a, dict) and isinstance(b, dict) and set(a) == set(b):
        return all(close(a[k], b[k], tol) for k in a)
    return a == b


def compare(golden: dict, rust: dict) -> tuple[int, int, list[str]]:
    keys = sorted(set(golden) | set(rust) - {"source"})
    keys = [k for k in keys if k != "source"]
    fails = []
    for k in keys:
        if k not in golden or k not in rust or not close(golden[k], rust[k]):
            fails.append(k)
    return len(keys) - len(fails), len(fails), fails


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args()
    verify_python_lib_frozen()
    if not args.check or not GOLDEN.exists():
        subprocess.check_call([sys.executable, str(ROOT / "tools" / "generate_golden.py")])
    golden = json.loads(GOLDEN.read_text())
    rust = rust_dump()
    matched, failed, keys = compare(golden, rust)
    report = {"matched": matched, "failed": failed, "gap": failed, "fail_keys": keys}
    print(json.dumps(report, indent=2))
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())
