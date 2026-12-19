# Parity report

Copyright 2026 Roy Woods.

The Rust port is compared with the frozen Python reference using
`tools/parity_check.py --check`.

## Frozen reference

- `source_commit`: `ae0803df80a60f30571170540e9c3bca6ead2675`
- Python library paths: `khoros_cantata/`
- Verification: `git diff --quiet <sha> HEAD -- khoros_cantata`

## Golden cases

FFT forward/round-trip, sine, convolution, stats, expression `1+2*3`, KDBM
hashes, workspace parse counts, `parse_command` for `kclip`, and registry
`kneg` / `kadd` / `kclip`.

## Latest local result

- matched: 14
- failed: 0
- gap: 0

## Known scope notes

The Rust operator registry implements the NativeOperatorRegistry defaults plus
a clean-room subset needed to run the synthetic examples (`kfft`, `kgsin`,
`kstats`, `klinearop`, `kema`, and related helpers). The full 134-operator
Python library remains available in the unchanged Python package. SciPy-only
Python operators are not reimplemented in Rust in this change.
