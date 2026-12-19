#!/usr/bin/env python3
"""Build docs/USER_MANUAL.docx from docs/USER_MANUAL.md."""

from pathlib import Path

from docx import Document

ROOT = Path(__file__).resolve().parents[1]
src = (ROOT / "docs" / "USER_MANUAL.md").read_text()
doc = Document()
doc.add_heading("Khoros Cantata user manual", 0)
for line in src.splitlines():
    if line.startswith("# "):
        continue
    if line.startswith("## "):
        doc.add_heading(line[3:], 1)
    elif line.startswith("### "):
        doc.add_heading(line[4:], 2)
    elif line.startswith("- "):
        doc.add_paragraph(line[2:], style="List Bullet")
    elif line.strip() == "":
        continue
    else:
        doc.add_paragraph(line)
out = ROOT / "docs" / "USER_MANUAL.docx"
doc.save(out)
print(f"wrote {out}")
