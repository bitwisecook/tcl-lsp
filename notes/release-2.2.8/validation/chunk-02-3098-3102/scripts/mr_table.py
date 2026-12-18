#!/usr/bin/env python3
"""mr_table.py : one-line-per-minrepro table (tcl8.6): CLI 1-based, LSP 0-based, tclsh. Reads minrepro-cli-tclsh.md and lsp-mr-*.json"""
import re, json, sys, glob
O = "/home/user/audit/notes/release-2.2.8/validation/chunk-02-3098-3102"
S = "/tmp/claude-0/s/252694261972/scratchpad/v3112/res"
md = open(f"{O}/minrepro-cli-tclsh.md").read()
lsp = {}
for f in ["lsp-mr-tcl8.6.json", "lsp-mr-M-tcl8.6.json"]:
    lsp.update(json.load(open(f"{S}/{f}"))["results"])
out = ["| repro | CLI W210 b0 / b1 / fixed (tcl8.6, 1-based line:col) | LSP W210 b0 / b1 / fixed (tcl8.6, 0-based line:col) | tclsh 8.6 |", "|---|---|---|---|"]
for blk in md.split("\n## ")[1:]:
    n = blk.split("\n")[0]
    row = [l for l in blk.split("\n") if l.startswith("| tcl8.6")][0].split("|")
    cli = " / ".join(x.strip() for x in row[2:5])
    l = lsp.get(n)
    lp = " / ".join((",".join(f"{a}:{c}" for a, c in l[b]) or "-") for b in ("b0", "b1", "fixed")) if l else "n/a"
    out.append(f"| {n} | {cli} | {lp} | {row[5].strip()} |")
open(f"{O}/minrepro-table.md", "w").write("\n".join(out) + "\n")
print("\n".join(out))
