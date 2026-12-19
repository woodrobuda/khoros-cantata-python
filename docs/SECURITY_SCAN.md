# Security scan

Copyright 2026 Roy Woods.

CI runs:

- `cargo audit`
- `cargo deny check`
- `pip-audit`

Rust dependencies are pinned to versions compatible with the CI toolchain and
use OSI-approved licenses (Apache-2.0, MIT, BSD, ISC, and similar). SQLite is
bundled through `rusqlite` for the local IR store.

AI features are compiled only with `--features ai` and stay disabled unless
`KHOROS_CANTATA_AI=1`. They are advisory and read-only.

## Local results before the pull request

- `cargo audit`: no vulnerabilities found (89 crate dependencies scanned).
- `cargo deny check`: advisories ok, bans ok, licenses ok, sources ok.
- `pip-audit` of pinned `numpy` and `scipy`: no known vulnerabilities found.

CI re-runs the same scanners on the pull request.
