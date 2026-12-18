#!/usr/bin/env python3
"""Full tabulation -> results/SUMMARY.md and results/changes.tsv. Usage: analyse2.py RESULTS FIXDIR"""
import json, sys, os, collections, re
res, fix = sys.argv[1:3]
O = json.load(open(f"{res}/oracle.json")); B = json.load(open(f"{res}/cli-base.json")); X = json.load(open(f"{res}/cli-fixed.json"))
M = json.load(open(f"{fix}/MANIFEST.json"))
_all = {"tcl8.4": "8.4", "tcl8.5": "8.5", "tcl8.6": "8.6", "tcl9.0": "9.0", "tcl9.1": "9.1"}
DV = {d: v for d, v in _all.items() if any(d in B.get(n, {}) and d in X.get(n, {}) for n in O)}
HAVE_JIM = any("jim" in B.get(n, {}) and "jim" in X.get(n, {}) for n in O)
print("dialects with complete clean data:", list(DV), "jim" if HAVE_JIM else "")
CATS = ["AGREE_CLEAN", "AGREE_ERR", "FALSE_POS", "MISS"]
def errs(r): return [d for d in r["diags"] if d[2] == "error"]
def score(r, o):
    return {(0, 0): "AGREE_CLEAN", (1, 1): "AGREE_ERR", (1, 0): "FALSE_POS", (0, 1): "MISS"}[(int(bool(errs(r))), int(o["status"] != "ok"))]
# reasons for score changes (name patterns), applied to tcl8.6/9.x rows
def reason(n, sb, sx, d=""):
    if d == "tcl8.5" and sb == "AGREE_ERR" and sx == "MISS" and not re.search(r"^(f-|a-events-(create[23]|new[12])|e-.*-define-then-bad)", n): return "tclsh8.5 here has no TclOO, so every fixture errors there; base E003 was incidental"
    if n == "g-req-tcl-oo.tcl": return "`package require tcl::oo` does not exist on tclsh8.6 (9.0+ only); base E003 was incidental"
    if sb == "FALSE_POS" and sx == "AGREE_CLEAN": return "false E003 removed (the #3060 fix)"
    if sb == "MISS" and sx == "AGREE_ERR": return "new true E002 (create with no name)"
    if re.search(r"create0\.tcl$", n) and sx == "FALSE_POS": return "E002 inside catch: generic analyser behaviour (same for `catch {string length}`), tclsh error is caught"
    if re.search(r"-(create-twice|create-after-destroy)\.tcl$|destroy-class-then-use|self-create|class-vs-obj|pinned-bad|all-registered-nearby", n): return "base E003 was accidental (tclsh error is runtime state / version); neither binary models it"
    if re.search(r"^f-.*-(wrong-sub-args|create-prefix|upper-create|method-on-class)\.tcl$", n): return "NEW MISS: wrong class subcommand lost its (accidental) E003; allow_unknown_subcommands=true"
    if re.search(r"^e-.*-define-then-bad\.tcl$", n): return "NEW MISS: `oo::define <registry class> method extra ...` then `$o extra 1 2` was E003 (true) on base, silent on fixed"
    if re.search(r"^m-(create-inst-|core-create-destroy-chain)", n): return "base E003 was on the create call itself (the false positive); fixed has no check on the instance call (allow_unknown_methods=true)"
    if re.search(r"^a-events-(create[23]|new[12])\.tcl$", n): return "NEW MISS: events ctor takes no args in Tcllib 2.0, registry says ?arg ...?"
    return ""
rows = []; tab = {b: collections.defaultdict(collections.Counter) for b in ("base", "fixed")}
cat_tab = {b: collections.defaultdict(collections.Counter) for b in ("base", "fixed")}
for n in sorted(O):
    key = n[:-4]
    for d, v in DV.items():
        if d not in B[n] or d not in X[n]: continue
        o = O[n][v]; sb, sx = score(B[n][d], o), score(X[n][d], o)
        tab["base"][d][sb] += 1; tab["fixed"][d][sx] += 1
        if d == "tcl9.0": cat_tab["base"][M[key]][sb] += 1; cat_tab["fixed"][M[key]][sx] += 1
        if B[n][d]["diags"] != X[n][d]["diags"]:
            rk = {"FALSE_POS": 0, "MISS": 1, "AGREE_CLEAN": 2, "AGREE_ERR": 2}
            verdict = "improvement" if rk[sx] > rk[sb] else "regression" if rk[sx] < rk[sb] else "neutral"
            rows.append((n, d, sb, sx, verdict, reason(n, sb, sx, d),
                         ";".join(f"{x[3]}@{x[0]}:{x[1]}" for x in B[n][d]["diags"] if x[2] in ("error", "warning")),
                         ";".join(f"{x[3]}@{x[0]}:{x[1]}" for x in X[n][d]["diags"] if x[2] in ("error", "warning")), o["status"]))
    if HAVE_JIM and "jim" in B[n] and "jim" in X[n] and B[n]["jim"]["diags"] != X[n]["jim"]["diags"]:
        rows.append((n, "jim", "-", "-", "neutral", "no oracle", ";".join(x[3] for x in B[n]["jim"]["diags"]), ";".join(x[3] for x in X[n]["jim"]["diags"]), "-"))
with open(f"{res}/changes.tsv", "w") as f:
    f.write("fixture\tdialect\tbase_score\tfixed_score\tverdict\treason\tbase_diags(err/warn)\tfixed_diags(err/warn)\ttclsh\n")
    for r in rows: f.write("\t".join(r) + "\n")
out = []
out.append("## Totals per binary and dialect (CLI; error-severity diagnostic vs tclsh error)\n")
out.append("| binary | dialect | AGREE_CLEAN | AGREE_ERR | FALSE_POS | MISS | total |\n|---|---|---|---|---|---|---|")
for b in ("fixed", "base"):
    for d in DV:
        c = tab[b][d]; out.append(f"| {b} | {d} | " + " | ".join(str(c[k]) for k in CATS) + f" | {sum(c.values())} |")
out.append("\n## Per category, tcl9.0 (fixed / base)\n")
out.append("| category | n | AGREE_CLEAN | AGREE_ERR | FALSE_POS | MISS |\n|---|---|---|---|---|---|")
for k in sorted(cat_tab["fixed"]):
    cf, cb = cat_tab["fixed"][k], cat_tab["base"][k]
    out.append(f"| {k} | {sum(cf.values())} | " + " | ".join(f"{cf[c]} / {cb[c]}" for c in CATS) + " |")
out.append("\n## Changes base -> fixed (fixture x dialect rows whose diagnostics differ)\n")
cnt = collections.Counter((r[1], r[4]) for r in rows)
out.append("| dialect | improvement | regression | neutral |\n|---|---|---|---|")
for d in list(DV) + (["jim"] if HAVE_JIM else []):
    out.append(f"| {d} | {cnt[(d,'improvement')]} | {cnt[(d,'regression')]} | {cnt[(d,'neutral')]} |")
out.append("\nRegression rows by reason (tcl9.0):\n")
rc = collections.Counter(r[5] or "(unexplained)" for r in rows if r[1] == "tcl9.0" and r[4] == "regression")
for k, v in rc.most_common(): out.append(f"- {v} x {k}")
open(f"{res}/SUMMARY.md", "w").write("\n".join(out) + "\n")
print("\n".join(out))
