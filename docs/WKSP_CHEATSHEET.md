# `.wksp` / `.wk` syntax cheat sheet

Clean-room summary of the historical workspace line layouts accepted by
`HistoricalWorkspaceParser` in this repository. This is not original Khoros
source.

## Records

| Line | Meaning |
| --- | --- |
| `VariablesBegin:` … `VariablesEnd:` | `name=value` pairs (`3`, `1.5`, `'hi'`) |
| `#AnnotationsBegin` … `#AnnotationsEnd` | Free-text annotations |
| `Glyph:TB:ONAME:ID:X:Y:VARS:COMMAND` | Explicit historical glyph |
| `Glyph:TB:ONAME:LABEL:ID:X:Y:VARS:COMMAND` | Khoros 2.x form; `LABEL` is often empty |
| `TB:ONAME:ID:X:Y:COMMAND` inside `#GlyphBegin` | Compact glyph-mode record |
| `Conditional:TB:ONAME:NAME:ID:X:Y:VARS:COMMAND` | Conditional glyph |
| `Connection:OUT:OPORT:IN:IPORT:` | Compact connection |
| `NodeConnection:OUT:OPORT:IN:IPORT:` | Named connection |
| `OUT:OPORT:IN:IPORT:` inside `#ConnectionBegin` | Bare connection-mode record |
| `#GlyphBegin` / `#GlyphEnd` | Glyph block; `#GlyphEnd` must clear parser mode |
| `#ConnectionBegin` / `#ConnectionEnd` | Connection block |
| `# …` | Comment (except annotation/variable markers) |

## Commands

Commands are stored as raw text and never executed by a shell.
`parse_command` extracts a program basename and `-option value` pairs.
A flag without a value becomes `True`. Negative numbers such as `-3.5` are values.

## Ports

Native operators typically use input `i` (or `i1`/`i2`) and output `o`.
`SAMPLEDATA:signals` publishes `signal`. `kcmplx2real` publishes `om`.

## Examples

See `examples/wksp/` for linear, branch, loop/procedure, merge, end-to-end,
RF, financial, and medical-style synthetic workspaces.
