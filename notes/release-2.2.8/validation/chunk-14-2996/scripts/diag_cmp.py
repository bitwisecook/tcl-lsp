#!/usr/bin/env python3
import json, os, re, sys, collections
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
idx = {}
for l in open(ROOT + "/fixtures/INDEX.txt"):
    a, b = l.strip().split(" ", 1); idx[int(a[3:])] = b
res = []
for d in sys.argv[1:]:
    p1, p2 = f"{ROOT}/diag/fixed_{d}.json", f"{ROOT}/diag/base_{d}.json"
    if not (os.path.exists(p1) and os.path.getsize(p1) and os.path.getsize(p2)): print(d, "not ready"); continue
    def load(p):
        m = {}
        for e in json.load(open(p)):
            i = int(re.search(r"fx_(\d+)", e["file"]).group(1))
            m[i] = sorted((x["line"], x["column"], x["severity"], x["code"], x["message"]) for x in e["diagnostics"])
        return m
    F, B = load(p1), load(p2)
    changed = [i for i in F if F[i] != B.get(i)]
    codes = collections.Counter(); 
    print(f"== tcl{d}: files {len(F)}, files with changed diagnostics {len(changed)}")
    for i in changed:
        add = [x for x in F[i] if x not in B[i]]; rem = [x for x in B[i] if x not in F[i]]
        for x in add: codes[("added in fixed", x[3], x[2])] += 1
        for x in rem: codes[("removed in fixed", x[3], x[2])] += 1
        res.append((d, i, idx[i], add, rem))
    for k in sorted(codes): print("  ", k, codes[k])
    allc = collections.Counter(x[3] + ":" + x[2] for v in F.values() for x in v)
    print("   code totals fixed:", dict(allc))
json.dump(res, open(ROOT + "/diag/diag_changes.json", "w"), ensure_ascii=False, indent=1)
for d, i, t, add, rem in res[:40]:
    print(d, i, t, "ADDED", [(x[3], x[0], x[4][:50]) for x in add], "REMOVED", [(x[3], x[0], x[4][:50]) for x in rem])
