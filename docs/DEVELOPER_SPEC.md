# Developer specification

Copyright 2026 Roy Woods. Apache-2.0.

## Layout

- `khoros_cantata/` — frozen Python reference library (behavior must stay intact).
- `tests/test_char_*.py` — Python characterization tests.
- `rust/` — Cargo workspace with crate `khoros_cantata`.
- `examples/wksp/` — clean-room synthetic workspaces.
- `tools/generate_golden.py` and `tools/parity_check.py` — cross-language parity.

## Parity rule

Match the existing Python implementation, including FFT/convolution scaling and
format quirks. Do not “correct” historical behavior.

Frozen Python `source_commit` is recorded in `rust/parity/SOURCE_COMMIT`.
CI verifies:

```
git diff --quiet <sha> HEAD -- khoros_cantata
```

with `fetch-depth: 0`. It does **not** require `HEAD == <sha>`.

## Rust crate

Modules: `kernel`, `workspace_runtime`, `phase21_numeric`, `kdbm_compat`,
`viff`, `kdms_object`, `cms`, `kforms_compat`, `operators`, `ir`, `examples`.
Optional `ai` feature.

CLI binary `khoros-cantata` matches `inspect`, `run`, `check`, `inventory`
and adds example/IR commands.

## Clean-room constraint

Port only the public Python code in this repository. Do not import private
Khoral/LBL/Berkeley-derived Khoros source.

## Tests

```
python -m pytest tests
cargo test --manifest-path rust/Cargo.toml
python tools/parity_check.py --check
cargo run --manifest-path rust/Cargo.toml -- examples-validate
```
