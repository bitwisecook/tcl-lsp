#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Write the `Filed under` back-link of every evidence/tcl/bigip-bq-*.md from the question files that cite it.
Run after emit.py; reports evidence that no question cites."""

import collections
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
back = collections.defaultdict(list)
for p in sorted((ROOT / "evidence/bigip/questions").glob("*.md")):
    if p.name in ("README.md", "TEMPLATE.md"):
        continue
    for m in re.finditer(r"\.\./\.\./tcl/(bigip-bq-[^)]+\.md)", p.read_text()):
        if p.stem not in back[m.group(1)]:
            back[m.group(1)].append(p.stem)
orphans = []
for e in sorted((ROOT / "evidence/tcl").glob("bigip-bq-*.md")):
    qs = back.get(e.name)
    if not qs:
        orphans.append(e.name)
        continue
    t = re.sub(r"Filed under [^\n]*\n\n", "", e.read_text())
    links = ", ".join(f"[{s}](../bigip/questions/{s}.md)" for s in qs)
    e.write_text(
        t.replace("## Assumptions\n", f"Filed under {links}.\n\n## Assumptions\n", 1)
    )
print("not cited by any question:", orphans or "none")
