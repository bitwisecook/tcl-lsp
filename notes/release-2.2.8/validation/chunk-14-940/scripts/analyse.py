#!/usr/bin/env python3
import json, sys, collections, os
R = sys.argv[1]
man = {m["id"]: m for m in json.load(open("fixtures/manifest.json"))}
res = json.load(open(R))
S = ("S100", "S101", "S102")
tab = {}   # (bin,dialect,fid) -> list of diags
for b in res:
    for r in b["rows"]:
        fid = os.path.basename(r["file"])[:-4]
        tab[(r["bin"], b["dialect"], fid)] = [tuple(d) for d in r["diags"]]
D = ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"]
def shim(l): return [d for d in l if d[3] in S]
print("## counts per binary/dialect (S100/S101/S102 diagnostics; fixtures with any)")
for bn in ("base", "fixed"):
    for d in D:
        c = collections.Counter(); nf = 0
        for fid in man:
            s = shim(tab[(bn, d, fid)]); nf += bool(s)
            for x in s: c[x[3]] += 1
        print(f"{bn:6} {d}  S100={c['S100']:4} S101={c['S101']:4} S102={c['S102']:4}  fixtures_with_any={nf}")
print("\n## changes base->fixed (any dialect), shimmer codes only")
chg = []
for fid in man:
    for d in D:
        a, b = sorted(shim(tab[("base", d, fid)])), sorted(shim(tab[("fixed", d, fid)]))
        if a != b: chg.append((fid, d, a, b))
byf = collections.defaultdict(list)
for fid, d, a, b in chg: byf[fid].append((d, a, b))
for fid, l in byf.items():
    print(f"{fid} [{man[fid]['expect']}] dialects={[x[0] for x in l]} base={len(l[0][1])} fixed={len(l[0][2])}")
print("\n## non-shimmer diagnostic changes (any code other than S100-102)")
for fid in man:
    for d in D:
        a = sorted(x for x in tab[("base", d, fid)] if x[3] not in S); b = sorted(x for x in tab[("fixed", d, fid)] if x[3] not in S)
        if a != b: print(fid, d, a, b)
print("\n## expectation scoring on fixed vs base")
for bn in ("base", "fixed"):
    sc = collections.Counter()
    for fid, m in man.items():
        for d in D:
            has = bool(shim(tab[(bn, d, fid)]))
            sc[(m["cat"], m["expect"], "warn" if has else "clear")] += 1
    print(bn)
    for k in sorted(sc): print("  ", k, sc[k])
# inconsistency across dialects
print("\n## dialect-inconsistent (fixed)")
for fid in man:
    s = {d: tuple(shim(tab[("fixed", d, fid)])) for d in D}
    if len({bool(v) for v in s.values()}) > 1: print(fid, {d: len(v) for d, v in s.items()})
json.dump({"|".join(k): v for k, v in tab.items()}, open("results/table.json", "w"))
