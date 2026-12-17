#!/usr/bin/env python3
"""nav.py FILE:LINE0:COL0 ... [--dialect D]  -> hover/definition on fixed and base (0-based positions)."""
import sys, tempfile, shutil
from pathlib import Path
from core import *
args = [a for a in sys.argv[1:] if not a.startswith("--")]
dialect = "tcl8.6"
if "--dialect" in sys.argv: dialect = sys.argv[sys.argv.index("--dialect")+1]; args = [a for a in args if a != dialect]
f = Path(args[0]); lines = f.read_text().split("\n")
def parse(a):
    l, rest = a.split(":", 1)
    l = int(l)
    if rest.isdigit(): return l, int(rest)
    return l, lines[l].index(rest) + 1   # token form  LINE0:TOKEN  -> 1 char into TOKEN
sites = [parse(a) for a in args[1:]]
for b in ("fixed", "base"):
    with tempfile.TemporaryDirectory(dir=str(SCR)) as tmp:
        root = Path(tmp); paths = workspace({f.name: f.read_text()}, dialect, root)
        navs = [{"id": f"{l}:{c}", "file": f.name, "line0": l, "col0": c} for l, c in sites]
        r = run_lsp(BINS[b][1], root, paths, navs)
        for k, v in r["nav"].items():
            h = (v["hover"] or "none").replace("\n", " ")[:90]
            print(f"{b:5} {k:6} def={[x[1] for x in v['definition']]} hover={h}")
