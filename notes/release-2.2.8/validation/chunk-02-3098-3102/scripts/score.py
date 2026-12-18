#!/usr/bin/env python3
"""score.py RESDIR FXDIR OUTDIR : classify each fixture x dialect x binary against tclsh; tabulate; list changes."""
import json, sys, os, re
from collections import Counter, defaultdict
res, fxdir, out = sys.argv[1:4]
os.makedirs(out, exist_ok=True)
nat = json.load(open(f"{res}/native.json"))
man = json.load(open(f"{fxdir}/manifest.json"))
bins = ["b0", "b1", "fixed"]
cli = {}
for b in bins:
    fn = [f for f in os.listdir(res) if f.startswith(f"cli-{b}.json")]
    cli[b] = json.load(open(f"{res}/cli-{b}.json"))["results"]
dialects = ["tcl8.4","tcl8.5","tcl8.6","tcl9.0","tcl9.1"]
base = lambda v: re.sub(r"\(.*", "", v or "")
def posok(name, row):
    try:
        lines = open(f"{fxdir}/{name}.tcl").read().split("\n")
        seg = lines[row["line1"]-1][row["col1"]-1:]
        v = row["var"] or ""
        return bool(re.match(r"\$\{?" + re.escape(base(v)), seg)) or seg.startswith(base(v))
    except Exception:
        return None
def classify(name, d, b):
    n = nat[name][d]
    rows = [r for r in cli[b].get(name, {}).get(d, []) if r["kind"] == "active"]
    warned = {base(r["var"]) for r in rows}
    if n["other_err"]:
        return "IND", rows, False
    absent = {base(a) for a in n["absent"]}
    if absent:
        if warned & absent:
            extra = bool(warned - absent)
            return "TP", rows, extra
        return "FN", rows, bool(warned)
    return ("FP" if warned else "TN"), rows, False
table = defaultdict(Counter)       # (group,binary,dialect) -> counts
per = {}                           # (name,d) -> {b: cls}
detail = {}
for name in sorted(nat):
    for d in dialects:
        per[(name, d)] = {}
        for b in bins:
            c, rows, extra = classify(name, d, b)
            per[(name, d)][b] = c
            detail[(name, d, b)] = [(r["line1"], r["col1"], r["var"], posok(name, r)) for r in rows]
            table[(man[name], b, d)][c] += 1
            if extra and c == "TP": table[(man[name], b, d)]["TP_extra_var"] += 1
            if c == "TP" and any(p[3] is False for p in detail[(name, d, b)]): table[(man[name], b, d)]["TP_pos_off"] += 1
L = []
L.append("| group | binary | dialect | TP | TN | FP | FN | IND | TP w/ extra var | TP pos not at `$var` |\n|---|---|---|---|---|---|---|---|---|---|")
for g in ("3098", "tcltest", "tcltest2"):
    for b in bins:
        tot = Counter()
        for d in dialects:
            c = table[(g, b, d)]; tot.update(c)
            L.append(f"| {g} | {b} | {d} | {c['TP']} | {c['TN']} | {c['FP']} | {c['FN']} | {c['IND']} | {c['TP_extra_var']} | {c['TP_pos_off']} |")
        L.append(f"| **{g}** | **{b}** | **all** | {tot['TP']} | {tot['TN']} | {tot['FP']} | {tot['FN']} | {tot['IND']} | {tot['TP_extra_var']} | {tot['TP_pos_off']} |")
open(f"{out}/totals.md", "w").write("\n".join(L) + "\n")
print("\n".join(l for l in L if l.startswith("| **")))
# changes
chg = []
for (name, d), v in sorted(per.items()):
    if len({v[b] for b in bins}) > 1:
        chg.append((name, d, v["b0"], v["b1"], v["fixed"]))
with open(f"{out}/changed-classification.tsv", "w") as f:
    f.write("fixture\tdialect\tb0(parent of #3112)\tb1(899dcbed, parent of #3113)\tfixed(504254ba)\tfixed_W210_pos_1based\tgroup\n")
    for name, d, a, b1, c in chg:
        pos = ";".join(f"{p[2]}@{p[0]}:{p[1]}" for p in detail[(name, d, "fixed")]) or "-"
        f.write(f"{name}\t{d}\t{a}\t{b1}\t{c}\t{pos}\t{man[name]}\n")
print("changed fixture-dialect rows:", len(chg), " distinct fixtures:", len({c[0] for c in chg}))
# raw
with open(f"{out}/all-scores.tsv", "w") as f:
    f.write("fixture\tgroup\tdialect\tnative_absent\tnative_other_err\tb0\tb1\tfixed\tb0_pos\tb1_pos\tfixed_pos\n")
    for (name, d), v in sorted(per.items()):
        n = nat[name][d]
        ps = [";".join(f"{p[2]}@{p[0]}:{p[1]}" for p in detail[(name, d, b)]) or "-" for b in bins]
        f.write(f"{name}\t{man[name]}\t{d}\t{','.join(n['absent']) or '-'}\t{n['other_err']}\t{v['b0']}\t{v['b1']}\t{v['fixed']}\t{ps[0]}\t{ps[1]}\t{ps[2]}\n")
# wrong on fixed
wr = [(n, d, v) for (n, d), v in sorted(per.items()) if v["fixed"] in ("FP", "FN")]
with open(f"{out}/wrong-on-fixed.tsv", "w") as f:
    f.write("fixture\tdialect\tgroup\tb0\tb1\tfixed\tnative_absent\tfixed_pos\n")
    for n, d, v in wr:
        f.write(f"{n}\t{d}\t{man[n]}\t{v['b0']}\t{v['b1']}\t{v['fixed']}\t{','.join(nat[n][d]['absent']) or '-'}\t{';'.join(f'{p[2]}@{p[0]}:{p[1]}' for p in detail[(n,d,'fixed')]) or '-'}\n")
print("wrong on fixed rows:", len(wr))
