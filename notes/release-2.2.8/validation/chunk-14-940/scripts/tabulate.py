#!/usr/bin/env python3
import json, collections, os
t = json.load(open("results/table.json")); man = {m["id"]: m for m in json.load(open("fixtures/manifest.json"))}
ts = json.load(open("results/tclsh.json"))
S = ("S100", "S101", "S102"); D = ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"]
ok = collections.defaultdict(dict)
for x in ts: ok[os.path.basename(x["file"])[:-4]][x["v"]] = x["rc"] == 0
override = {  # manual verdicts
 "C-031-strlen-top": "regression", "C-032-strlen-proc": "regression", "C-033-strmap-top": "regression", "C-034-strmap-proc": "regression",
 "E-029-strlen-after-loop-with-append-sibling": "regression", "X-011-nest-8-explicit": "improvement", "X-013-nest-14": "improvement", "F-062-chain-30-with-append": "neutral",
}
rows = ["id\tcat\texpect\ttclsh_ok_on\tbase_8.6\tfixed_8.6\tdialects_changed\tverdict"]
for fid, m in man.items():
    def summ(b, d): return ",".join(f"{x[3]}@{x[0]}:{x[1]}" for x in t[f"{b}|{d}|{fid}"] if x[3] in S) or "-"
    ch = [d for d in D if sorted(x for x in t[f"base|{d}|{fid}"] if x[3] in S) != sorted(x for x in t[f"fixed|{d}|{fid}"] if x[3] in S)]
    nb = len([x for x in t[f"base|tcl8.6|{fid}"] if x[3] in S]); nf = len([x for x in t[f"fixed|tcl8.6|{fid}"] if x[3] in S])
    if not ch: v = "unchanged"
    elif fid in override: v = override[fid]
    elif nf > nb: v = "regression"
    elif m["expect"] == "clear": v = "improvement"
    else: v = "neutral"
    okon = ",".join(v_ for v_ in ["8.4", "8.5", "8.6", "9.0", "9.1"] if ok[fid].get(v_)) or "none"
    rows.append("\t".join([fid, m["cat"], m["expect"], okon, summ("base", "tcl8.6"), summ("fixed", "tcl8.6"), ",".join(ch) or "-", v]))
open("results/fixtures.tsv", "w").write("\n".join(rows) + "\n")
c = collections.Counter(r.split("\t")[-1] for r in rows[1:]); print(c)
cat = collections.Counter((r.split("\t")[1], r.split("\t")[-1]) for r in rows[1:]); print(sorted(cat.items()))
