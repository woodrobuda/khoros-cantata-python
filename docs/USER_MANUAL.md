# User manual

Copyright 2026 Roy Woods. Apache-2.0.

This independent reconstruction is not an official Khoros or Cantata product.
Khoros and Cantata are names associated with their respective original owners.

## What this project is

A Python-native reconstruction of selected Cantata workspace, data, and
numerical behavior, plus a clean-room Rust port under `rust/`. The original
Python package remains the behavioral reference.

## Roles and workflows

### Analyst running a workspace

1. Write or open a `.wksp` / `.wk` file (see `docs/WKSP_CHEATSHEET.md`).
2. Inspect: `python -m khoros_cantata.cli inspect path.wksp`
3. Run: `python -m khoros_cantata.cli run path.wksp`
4. Rust equivalents: `cargo run --manifest-path rust/Cargo.toml -- inspect path.wksp`

### Developer checking numerical compatibility

`python -m khoros_cantata.cli check` runs Phase 21 checks. File-backed cases
skip when the historical corpus is absent.

### Example library and information retrieval

Synthetic clean-room examples live in `examples/wksp/`. Each subject run emits
a JSON record and can be indexed:

```
cargo run --manifest-path rust/Cargo.toml -- ir-emit --db ir_store.sqlite --json-dir ir_runs
cargo run --manifest-path rust/Cargo.toml -- ir-query --db ir_store.sqlite --subject rf --label burst_20hz
```

Subjects:

- **RF signal streams** — spectrum, SNR, bandwidth, center frequency; labeled emitters and bursts.
- **Financial signals** — returns, volatility, rolling-style stats. **Not financial advice.**
- **Medical-style images** — synthetic phantoms, histogram/edge stats, labeled regions.
  **Non-clinical / educational. Not medical advice or a diagnostic device.**

Query by subject, object/event label, feature threshold, or workflow metadata.
The CLI prints JSON so a person or an AI coding agent can call it as a tool.

### Advisory AI (off by default)

Build with `--features ai` and set `KHOROS_CANTATA_AI=1`. Tools are read-only:
workspace parse/explain, parse-error diagnosis, operator lookup, MCP-style
JSON, and a local chat page. A human must approve any change. Optional
OpenAI-compatible HTTP backends, including local models, are advisory only.

## Safety notes

Do not treat synthetic medical or financial examples as real-world advice.
Do not expect the private historical corpus to be present in this public repo.
