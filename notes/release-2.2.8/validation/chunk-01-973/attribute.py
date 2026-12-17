#!/usr/bin/env python3
"""Attribute each problem repro to #3056 (eb43eccf) or to the later rust head (67b9a2b7): run fx/min repros on base, eb43, fixed."""
import json, sys
from core import *
from min_check import items, run, NAV
sel = sys.argv[1:] or ["m01", "m02", "m03", "m04", "m05", "m06", "m07", "m21", "m23", "m24"]
out = {}
for name, files, order in items():
    if not any(name.startswith(x) for x in sel): continue
    out[name] = {}
    for b in ("base", "eb43", "fixed"):
        r = run(name, files, order, "tcl8.6", b)
        w = [(d["code"], d["line1"], d["col1"]) for d in r["lsp"]]
        cw = [(d["code"], d["line1"], d["col1"]) for d in r["cli"]]
        nav = {k: {"def": [list(x) for x in v["definition"]], "refs": len(v["references"]), "hover": bool(v["hover"])} for k, v in r["nav"].items()}
        out[name][b] = {"cli": cw, "lsp": w, "nav": nav}
        print(name, b, "cli", cw, "lsp", w, nav, flush=True)
json.dump(out, open(HERE / "results/attribution.json", "w"), indent=1)
