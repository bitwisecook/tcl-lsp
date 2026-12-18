#!/usr/bin/env python3
"""Score results against tclsh; tabulate; list base->fixed changes. Usage: analyse.py RESULTS_DIR FIXDIR"""
import json, sys, os, collections
res, fix = sys.argv[1:3]
O = json.load(open(f"{res}/oracle.json"))
B = json.load(open(f"{res}/cli-base.json"))
X = json.load(open(f"{res}/cli-fixed.json"))
M = json.load(open(f"{fix}/MANIFEST.json"))
DV = {"tcl8.4": "8.4", "tcl8.5": "8.5", "tcl8.6": "8.6", "tcl9.0": "9.0", "tcl9.1": "9.1"}
def has_err(r):
    return any(d[2] == "error" for d in (r["diags"] or []))
def score(r, o):
    e = has_err(r); t = o["status"] != "ok"
    return {(False, False): "AGREE_CLEAN", (True, True): "AGREE_ERR", (True, False): "FALSE_POS", (False, True): "MISS"}[(e, t)]
rank = {"AGREE_CLEAN": 2, "AGREE_ERR": 2, "FALSE_POS": 0, "MISS": 1}
tab = {b: collections.defaultdict(collections.Counter) for b in ("base", "fixed")}
changes = []
unparsed = 0
for n in sorted(O):
    for d, v in DV.items():
        o = O[n][v]
        sb, sx = score(B[n][d], o), score(X[n][d], o)
        tab["base"][d][sb] += 1; tab["fixed"][d][sx] += 1
        if B[n][d]["diags"] is None or X[n][d]["diags"] is None: unparsed += 1
        if B[n][d]["diags"] != X[n][d]["diags"]:
            if rank[sx] > rank[sb] or (sb in ("FALSE_POS", "MISS") and sx in ("AGREE_CLEAN", "AGREE_ERR")): verdict = "improvement"
            elif rank[sx] < rank[sb] or (sb in ("AGREE_CLEAN", "AGREE_ERR") and sx in ("FALSE_POS", "MISS")): verdict = "regression"
            else: verdict = "neutral"
            changes.append((n, d, sb, sx, verdict))
    # jim: no oracle, diff only
    if B[n]["jim"]["diags"] != X[n]["jim"]["diags"]:
        changes.append((n, "jim", "-", "-", "neutral?(no oracle)"))
print("unparsed runs:", unparsed)
cats = ["AGREE_CLEAN", "AGREE_ERR", "FALSE_POS", "MISS"]
print("\n| binary | dialect | " + " | ".join(cats) + " | total |\n|---|---|" + "---|" * 5)
for b in ("base", "fixed"):
    for d in DV:
        c = tab[b][d]
        print(f"| {b} | {d} | " + " | ".join(str(c[k]) for k in cats) + f" | {sum(c.values())} |")
print("\nchanges base->fixed:", len(changes))
cnt = collections.Counter((c[4], c[1]) for c in changes)
for k, v in sorted(cnt.items()): print(k, v)
json.dump(changes, open(f"{res}/changes.json", "w"), indent=1)
# detail lists
def detail(kind, b):
    return None
for n in sorted(O):
    pass
