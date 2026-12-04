#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Fill the empty "Observed result" row of each BIGIP-NAME check in bigip-name-checks.md from
$BQ_RUNS/checks-summary.json (written by check_emit.py): one row per context, verdict against the tclsh 8.4.13 control,
linking the check's question file."""

from __future__ import annotations

import json
import os
import re
from pathlib import Path

from checks import DOC

RUNS = Path(os.environ.get("BQ_RUNS", "/tmp/claude-501/bq/runs"))
REL = "21.1.0.1 build 0.0.26"
CTXN = {"tmm": "TMM", "cli": "cli script", "iapp": "iApp", "icall": "iCall"}
EMPTY = "| Observed result | BIG-IP build | Environment | Date | Verdict |\n|---|---|---|---|---|\n| | | | | |\n"


def esc(s: str) -> str:
    return s.replace("|", "\\|").replace("\n", " ")


def short(per: dict, n: int = 6, width: int = 60) -> str:
    out = []
    for k, v in list(per.items())[:n]:
        v = v if len(v) <= width else v[:width] + "…"
        out.append(f"`{k}` `{v}`" if v else f"`{k}` (empty)")
    return ", ".join(out) + (", …" if len(per) > n else "")


def rows(cid: str, v: dict) -> list[str]:
    link = f"([question](../../../evidence/bigip/questions/bigip-name-{cid[-3:]}.md))"
    if v["kind"] == "special":
        lines = [re.sub(r"^BNC\|[^|]+\|", "", l) for l in v["lines"][:8]]
        res = (
            f"Loads {v['loads']}; "
            + "; ".join(f"`{l[:70]}`" for l in lines)
            + " "
            + link
        )
        return [f"| {esc(res)} | {REL} | TMM | 2026-11-28 | see question file |"]
    out = []
    for c in v["contexts"]:
        if c == "tclsh8.4":
            continue
        per = v["per_env"].get(c, {})
        d = v["diffs"].get(c)
        if not v["control"]:
            verdict = "no stock control"
        elif d:
            verdict = "differs from 8.4.13 in " + ", ".join(f"`{k}`" for k in d[:6])
        else:
            verdict = "matches 8.4.13"
        res = (
            ("refused at load; " if c == "tmm" and v.get("tmm_load") else "")
            + short(per)
            + " "
            + link
        )
        out.append(f"| {esc(res)} | {REL} | {CTXN[c]} | 2026-11-28 | {esc(verdict)} |")
    return out


def main() -> int:
    s = json.loads((RUNS / "checks-summary.json").read_text())
    doc = DOC.read_text()
    filled = 0
    for cid, v in sorted(s.items()):
        i = doc.find(f"#### {cid} — ")
        j = doc.find("\n#### ", i + 5)
        j = len(doc) if j < 0 else j
        sec = doc[i:j]
        if EMPTY not in sec:
            continue
        table = (
            "| Observed result | BIG-IP build | Environment | Date | Verdict |\n|---|---|---|---|---|\n"
            + "\n".join(rows(cid, v))
            + "\n"
        )
        doc = doc[:i] + sec.replace(EMPTY, table, 1) + doc[j:]
        filled += 1
    DOC.write_text(doc)
    print(filled, "checks filled")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
