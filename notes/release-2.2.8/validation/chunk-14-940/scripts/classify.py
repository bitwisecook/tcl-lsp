#!/usr/bin/env python3
import json, collections, os
t = json.load(open("results/table.json")); man = {m["id"]: m for m in json.load(open("fixtures/manifest.json"))}
S = ("S100", "S101", "S102"); D = ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"]
rows = []
added_any = False
for fid, m in man.items():
    lost = collections.Counter(); new = collections.Counter(); per = {}
    for d in D:
        a = collections.Counter(tuple(x) for x in t[f"base|{d}|{fid}"] if x[3] in S)
        b = collections.Counter(tuple(x) for x in t[f"fixed|{d}|{fid}"] if x[3] in S)
        l = a - b; n = b - a
        if l or n: per[d] = (sorted(l.elements()), sorted(n.elements()))
    if per:
        d0 = next(iter(per))
        L, N = per[d0]
        rows.append((fid, m["expect"], list(per), L, N))
print("changed fixtures:", len(rows))
print("fixtures with ANY NEW shimmer diagnostic in fixed:", [r[0] for r in rows if r[4]])
codes = collections.Counter(x[3] for r in rows for x in r[3]); print("lost codes (first-dialect):", dict(codes))
by = collections.Counter((r[1], bool(r[4])) for r in rows); print("by expect:", dict(by))
for r in rows:
    if r[1] != "clear": print("NOT-clear-expected change:", r[0], r[1], r[2], "lost=", [(x[0], x[1], x[3]) for x in r[3]], "new=", r[4])
json.dump([[r[0], r[1], r[2], r[3], r[4]] for r in rows], open("results/changed.json", "w"))
# still wrong on fixed (expect clear but warns) / expect warn but clear, in tcl8.6, with base status
print("\n== fixed warns but expected clear (tcl8.6), with base")
for fid, m in man.items():
    f = [x for x in t[f"fixed|tcl8.6|{fid}"] if x[3] in S]; b = [x for x in t[f"base|tcl8.6|{fid}"] if x[3] in S]
    if m["expect"] == "clear" and f: print(f"  {fid}: base={len(b)} fixed={len(f)} {sorted(set(x[3] for x in f))}")
print("\n== fixed clear but expected warn (tcl8.6), with base")
for fid, m in man.items():
    f = [x for x in t[f"fixed|tcl8.6|{fid}"] if x[3] in S]; b = [x for x in t[f"base|tcl8.6|{fid}"] if x[3] in S]
    if m["expect"] == "warn" and not f: print(f"  {fid}: base={len(b)} fixed=0")
