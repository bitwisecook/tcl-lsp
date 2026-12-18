#!/usr/bin/env python3
"""Phase C: summarise scores.json -> matrix.csv, summary.json and markdown tables."""
import json, os, re, sys, csv, glob
from collections import Counter, defaultdict
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
S = json.load(open(ROOT + "/results/scores.json"))
idx = {}
for l in open(ROOT + "/fixtures/INDEX.txt"):
    a, b = l.strip().split(" ", 1); idx[int(a[3:])] = b
rows = []
for k, v in S.items():
    i, b, m, d = k.split("|")
    rows.append((int(i), idx[int(i)], b, m, d, v["status"], ",".join(v["why"]), " ".join(v["codes"]), v["t"]))
rows.sort()
with open(ROOT + "/results/matrix.csv", "w", newline="") as fh:
    w = csv.writer(fh); w.writerow(["fx", "tag", "bin", "mode", "dialect", "status", "why", "ocodes", "tclsh_s"]); w.writerows(rows)
# totals
tot = Counter((r[2], r[3], r[5]) for r in rows)
print("TOTALS (cells = fixture x dialect)")
for b in ("fixed", "base"):
    for m in ("opt", "min", "minc"):
        print(b, m, {s: tot[(b, m, s)] for s in ("MATCH", "MISMATCH", "TOOLFAIL")})
# per dialect
print("PER DIALECT mismatches")
pd = Counter((r[2], r[3], r[4]) for r in rows if r[5] != "MATCH")
for k in sorted(pd): print(k, pd[k])
# diffs between base and fixed per (fx, mode, dialect)
cell = {(r[0], r[3], r[4], r[2]): r for r in rows}
chg = []
for (i, m, d, b), r in cell.items():
    if b != "fixed": continue
    o = cell.get((i, m, d, "base"))
    if o and o[5] != r[5]:
        chg.append((i, idx[i], m, d, o[5], r[5], r[7], o[7]))
chg.sort()
print("CHANGED cells:", len(chg))
for c in chg[:200]: print(c)
json.dump(chg, open(ROOT + "/results/changed.json", "w"), ensure_ascii=False)
# fixture level mismatch listing (fixed)
bad = defaultdict(list)
for r in rows:
    if r[5] != "MATCH": bad[(r[0], r[1], r[2], r[3])].append(r[4] + ("(" + r[6] + ")" if r[6] else ""))
json.dump({"|".join(map(str, k)): v for k, v in bad.items()}, open(ROOT + "/results/mismatch_fixtures.json", "w"), ensure_ascii=False)
print("distinct mismatching fixtures x mode x bin:", len(bad))
# O-code usage
oc = Counter()
for r in rows:
    for c in set(r[7].split()): oc[(r[2], r[3], c)] += 1
print("O-CODES")
for k in sorted(oc): 
    if k[1] == "opt": print(k, oc[k])
