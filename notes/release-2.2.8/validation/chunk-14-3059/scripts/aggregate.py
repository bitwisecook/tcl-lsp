#!/usr/bin/env python3
"""Aggregate leak scans. usage: aggregate.py RUNDIR"""
import json, re, sys, glob, os
from pathlib import Path
from collections import defaultdict
RUN = Path(sys.argv[1])
ALIAS = {"B1-home-not-ws":"B1-home-ws-outside-home","B2-home-ws-in-home":"B2-ws-in-home","C-inside-ws":"C-inside",
 "D1-ws-symlink-to-outside":"D1-symlink-in-ws-to-outside","D2-outside-symlink-to-ws":"D2-symlink-outside-to-ws",
 "E10-hash-question":"E10-hash-q","E9-tilde-spelling":"E9-tilde","F-windows":"F-windows","J-internal-relative":"J-internal-control"}
def srctext(layname):
    layname = ALIAS.get(layname, layname)
    for c in (RUN/"L"/layname/"w"/"main.tcl", RUN/"L"/layname/"h"/"w"/"main.tcl"):
        if c.exists(): return c.read_text()
    return ""
def section(where):
    if where.startswith("md:"): return where
    m = re.match(r"bundle\.(\w+)(?:\.(\w+))?", where)
    return "bundle." + ".".join(x for x in m.groups() if x)
def classify(lay, where, s):
    if "file://" in s: return "file-uri"
    paths = re.findall(r"(/[^\s()\"'\]]+)", s)
    src = srctext(lay)
    if paths and all(p in src for p in paths): return "echo-of-source-text"
    return "other-path"
def load(kind, tool):
    out = {}
    if tool == "cli":
        for f in glob.glob(str(RUN/"json"/"*.json")):
            lay = Path(f).stem; d = json.load(open(f))
            for k, v in d.items():
                kd, lab = k.split(":", 1)
                if kd == kind and "leaks" in v: out.setdefault(lay, {})[lab] = v["leaks"]
    else:
        f = RUN/f"lsp-summary-{kind}.json"
        if f.exists():
            d = json.load(open(f))
            for lay, r in d.items():
                for lab, v in r.items():
                    if "leaks" in v: out.setdefault(lay, {})[lab] = v["leaks"]
    return out
rows = defaultdict(lambda: defaultdict(set))
for tool in ("cli", "lsp"):
    for kind in ("fixed", "base"):
        for lay, labs in load(kind, tool).items():
            lay = ALIAS.get(lay, lay)
            for lab, leaks in labs.items():
                for where, needle, s in leaks:
                    # map md section naming differences across run dirs
                    rows[(lay, tool, kind)][(classify(lay if os.path.exists(RUN/"L"/lay) else lay, where, s), section(where))].add(lab)
cnt = defaultdict(int)
print("layout | tool | build | class | section | #reports")
for (lay, tool, kind), d in sorted(rows.items()):
    for (cls, sec), labs in sorted(d.items()):
        print(f"{lay} | {tool} | {kind} | {cls} | {sec} | {len(labs)}")
