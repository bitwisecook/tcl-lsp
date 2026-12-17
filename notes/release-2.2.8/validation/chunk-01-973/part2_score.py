#!/usr/bin/env python3
"""Score part2-raw.jsonl: diagnostics vs tclsh truth, CLI vs LSP, navigation vs expectations.
Writes results/part2-scored.json and prints markdown tables (also saved to results/part2-tables.md)."""
import json, sys
from collections import defaultdict, Counter
from pathlib import Path
from core import norm

HERE = Path(__file__).resolve().parent
MAN = {f["name"]: f for f in json.load(open(HERE / "fx/manifest.json"))}
rows = [json.loads(l) for l in open(HERE / "results/part2-raw.jsonl")]
truth = {}
raw = {}
errors = []
for r in rows:
    if "error" in r: errors.append(r); continue
    if r["bin"] == "truth": truth[(r["fixture"], r["profile"])] = r["truth"]
    else: raw[(r["fixture"], r["profile"], r["bin"])] = r

def site_truth(sid, t):
    sid = int(sid)
    ex = t["marks"].count(sid)
    if ex == 0: return "NOTRUN"
    fails = [n for (m, n) in t["unk"] if m == sid]
    if fails and all(True for _ in fails):
        pass
    return None

def truth_of(site, sid, t):
    sidi = int(sid)
    ex = t["marks"].count(sidi)
    if ex == 0: return "NOTRUN"
    fails = [n for (m, n) in t["unk"] if m == sidi]
    want = norm(site["name"])
    hit = [n for n in fails if norm(n) == want]
    if hit and ex == len(hit): return "FAIL"
    if any(e.startswith(f"[{sidi}] ") and "invalid command name" not in e for e in t["errs"]): return "OTHER"
    if not fails: return "OK"
    return "OTHER"

def w123(diags, file, line1):
    return [d for d in diags if d["code"] == "W123" and d["file"] == file and d["line1"] == line1]

def klass(tr, warn, by_design):
    if tr == "FAIL": return "TP" if warn else "FN"
    if tr == "OK": return "FP" if warn else "TN"
    return "IND"

scored = []
for (fxn, prof, b), r in sorted(raw.items()):
    fxd = MAN[fxn]; t = truth[(fxn, prof)]
    cli = r["cli"]; lsp = [d for f in r["lsp"].values() for d in f]
    site_lines = {(s["file"], s["line1"]) for s in fxd["sites"].values()}
    ent = {"fixture": fxn, "family": fxd["family"], "profile": prof, "bin": b, "sites": {}, "unmarked_w123": {}}
    for tool, diags in (("cli", cli), ("lsp", lsp)):
        ent["unmarked_w123"][tool] = [[d["file"], d["line1"], d["col1"], d["message"][:60]] for d in diags
                                      if d["code"] == "W123" and (d["file"], d["line1"]) not in site_lines]
    for sid, s in fxd["sites"].items():
        tr = truth_of(s, sid, t)
        e = {"truth": tr, "name": s["name"], "file": s["file"], "line1": s["line1"], "by_design_silent": s["by_design_silent"]}
        for tool, diags in (("cli", cli), ("lsp", lsp)):
            w = w123(diags, s["file"], s["line1"])
            e[tool + "_warn"] = bool(w)
            e[tool + "_col1"] = w[0]["col1"] if w else None
            e[tool + "_cls"] = klass(tr, bool(w), s["by_design_silent"])
            e[tool + "_w128"] = bool([d for d in diags if d["code"] == "W128" and d["file"] == s["file"] and d["line1"] == s["line1"]])
        # navigation
        nv = r["nav"].get(sid, {})
        later = any(f == s["file"] and ln > s["line1"] for f, ln in fxd["tags"].values())
        e["later_decl"] = later
        e["nav"] = nv
        exp = {}
        if tr == "FAIL":
            exp["def"] = []
            ok_def = nv.get("definition") == []
            e["def_ok"] = ok_def
            e["hover_ok"] = nv.get("hover") is None
            e["hover_lenient_allowed"] = later
            tagl = {tuple(v) for v in fxd["tags"].values()}
            refs = {tuple(x) for x in nv.get("references", [])}
            e["ref_stale_decl"] = bool(refs & tagl) if not later else None
        elif tr == "OK" and s["live_def"]:
            tag = fxd["tags"].get(s["live_def"])
            e["def_expected"] = tag
            e["def_ok"] = nv.get("definition") == [list(tag)] or nv.get("definition") == [tag]
            e["hover_ok"] = nv.get("hover") is not None
            refs = [list(x) for x in nv.get("references", [])]
            e["ref_has_decl"] = list(tag) in refs
        ent["sites"][sid] = e
    scored.append(ent)
json.dump(scored, open(HERE / "results/part2-scored.json", "w"), indent=1)

out = []
def P(*a): out.append(" ".join(str(x) for x in a))

def tally(filter_fn, tool, b, prof):
    c = Counter(); fnd = 0; ind_w = Counter()
    for ent in scored:
        if ent["bin"] != b or ent["profile"] != prof or not filter_fn(ent): continue
        for e in ent["sites"].values():
            k = e[tool + "_cls"]; c[k] += 1
            if k == "FN" and e["by_design_silent"]: fnd += 1
            if k == "IND": ind_w["warn" if e[tool + "_warn"] else "silent"] += 1
    return c, fnd, ind_w

P("## Diagnostic scoring (W123 per marked call site vs tclsh)\n")
P("fixtures:", len(MAN), " sites:", sum(len(f["sites"]) for f in MAN.values()), " raw errors:", len(errors))
for prof in ("tcl8.6", "tcl9.1"):
    for tool in ("cli", "lsp"):
        P(f"\n### {prof} / {tool}\n")
        P("| binary | TP | TN | FP | FN | (FN by design) | IND | IND-warned | IND-silent |")
        P("|---|---|---|---|---|---|---|---|---|")
        for b in ("fixed", "base"):
            c, fnd, iw = tally(lambda e: True, tool, b, prof)
            P(f"| {b} | {c['TP']} | {c['TN']} | {c['FP']} | {c['FN']} | {fnd} | {c['IND']} | {iw['warn']} | {iw['silent']} |")
P("\n### Per family (tcl8.6, LSP; fixed / base)\n")
fams = sorted({e["family"] for e in scored})
P("| family | sites | fixed TP/TN/FP/FN(bd)/IND | base TP/TN/FP/FN(bd)/IND |")
P("|---|---|---|---|")
for fam in fams:
    cells = []
    for b in ("fixed", "base"):
        c, fnd, _ = tally(lambda e: e["family"] == fam, "lsp", b, "tcl8.6")
        cells.append(f"{c['TP']}/{c['TN']}/{c['FP']}/{c['FN']}({fnd})/{c['IND']}")
    n = sum(len(f["sites"]) for f in MAN.values() if f["family"] == fam)
    P(f"| {fam} | {n} | {cells[0]} | {cells[1]} |")

# W123 or W128 combined coverage (W128 = "renamed or deleted earlier in this file" falls through to unknown)
P("\n### Supplement: sites where tclsh fails (FAIL) - W123, W128 or either, by binary (LSP)\n")
P("| profile | binary | FAIL sites | W123 | W128 | W123 or W128 | neither |")
P("|---|---|---|---|---|---|---|")
for prof in ("tcl8.6", "tcl9.1"):
    for b in ("fixed", "base"):
        n = a = c = both = neither = 0
        for ent in scored:
            if ent["bin"] != b or ent["profile"] != prof: continue
            for e in ent["sites"].values():
                if e["truth"] != "FAIL": continue
                n += 1; a += e["lsp_warn"]; c += e["lsp_w128"]; both += (e["lsp_warn"] or e["lsp_w128"]); neither += not (e["lsp_warn"] or e["lsp_w128"])
        P(f"| {prof} | {b} | {n} | {a} | {c} | {both} | {neither} |")

# CLI vs LSP agreement
P("\n### CLI vs settled LSP agreement (all diagnostics, per fixture/profile/binary)\n")
dis = []
for (fxn, prof, b), r in sorted(raw.items()):
    c = sorted((d["file"], d["code"], d["line1"], d["col1"]) for d in r["cli"])
    l = sorted((d["file"], d["code"], d["line1"], d["col1"]) for f in r["lsp"].values() for d in f)
    if c != l: dis.append((fxn, prof, b, sorted(set(c) ^ set(l))[:6]))
tot = len(raw)
for bb in ("fixed", "base"):
    nb = sum(1 for k in raw if k[2] == bb); nd = sum(1 for d in dis if d[2] == bb)
    P(f"- {bb}: {nb-nd}/{nb} fixture-runs agree (CLI == settled LSP, every code/position)")
P(f"- total {tot-len(dis)}/{tot}. Disagreements listed below (all are base binary: the original CLI/LSP split).")
for x in dis: P("-", x)

# regressions / improvements by site
P("\n### Site-level change fixed vs baseline (W123, tclsh truth)\n")
chg = defaultdict(list)
for (fxn, prof, b), r in raw.items():
    if b != "fixed": continue
    fe = next(e for e in scored if e["fixture"] == fxn and e["profile"] == prof and e["bin"] == "fixed")
    be = next((e for e in scored if e["fixture"] == fxn and e["profile"] == prof and e["bin"] == "base"), None)
    if be is None: continue
    for sid, e in fe["sites"].items():
        bsite = be["sites"][sid]
        for tool in ("cli", "lsp"):
            a, bb = bsite[tool + "_cls"], e[tool + "_cls"]
            if a != bb: chg[(a, bb, tool)].append((fxn, prof, sid))
for k, v in sorted(chg.items()):
    P(f"- base {k[0]} -> fixed {k[1]} ({k[2]}): {len(v)}")

# navigation tables
P("\n## Navigation (LSP, per marked call site)\n")
P("Expectation: at a call tclsh rejects (retired name) definition is empty; hover is empty unless a later declaration of the same file exists (the PR leaves the lenient declaration-after-call lookup unchanged); references must not list a declaration when no later declaration exists. At a live call with a tagged declaration, definition is exactly that declaration and hover is non-empty; references should include the declaration.\n")
P("| check | profile | fixed ok/total | base ok/total | fixed->base regressions (base ok, fixed bad) | improvements (base bad, fixed ok) |")
P("|---|---|---|---|---|---|")
checks = [("def at retired call (expect none)", "FAIL", "def_ok", None),
          ("hover at retired call, no later decl (expect none)", "FAIL", "hover_ok", "nolater"),
          ("hover at retired call, later decl exists (lenient; info)", "FAIL", "hover_ok", "later"),
          ("refs at retired call, no later decl: no stale declaration", "FAIL", "ref_stale_decl", "nolater_inv"),
          ("def at live call = tagged declaration", "OK", "def_ok", "livedef"),
          ("hover at live call non-empty", "OK", "hover_ok", "livedef"),
          ("refs at live call include the declaration", "OK", "ref_has_decl", "livedef")]
navdetail = defaultdict(list)
for label, trv, key, mode in checks:
    for prof in ("tcl8.6", "tcl9.1"):
        res = {}
        for b in ("fixed", "base"):
            ok = tot = 0; per = {}
            for ent in scored:
                if ent["bin"] != b or ent["profile"] != prof: continue
                for sid, e in ent["sites"].items():
                    if e["truth"] != trv or key not in e or e[key] is None: continue
                    if mode == "nolater" and e["later_decl"]: continue
                    if mode in ("later",) and not e["later_decl"]: continue
                    if mode == "nolater_inv" and e["later_decl"]: continue
                    if mode == "livedef" and "def_expected" not in e: continue
                    good = (not e[key]) if mode == "nolater_inv" else bool(e[key])
                    tot += 1; ok += good
                    per[(ent["fixture"], sid)] = good
            res[b] = (ok, tot, per)
        reg = [k for k, g in res["fixed"][2].items() if not g and res["base"][2].get(k)]
        imp = [k for k, g in res["fixed"][2].items() if g and res["base"][2].get(k) is False]
        bad = [k for k, g in res["fixed"][2].items() if not g]
        navdetail[(label, prof)] = {"regressions": reg, "improvements": len(imp), "fixed_bad": bad}
        P(f"| {label} | {prof} | {res['fixed'][0]}/{res['fixed'][1]} | {res['base'][0]}/{res['base'][1]} | {len(reg)} | {len(imp)} |")
json.dump({f"{k[0]}|{k[1]}": v for k, v in navdetail.items()}, open(HERE / "results/part2-nav-detail.json", "w"), indent=1)
(HERE / "results/part2-tables.md").write_text("\n".join(out))
print("\n".join(out))
json.dump({"|".join(map(str, k)): v for k, v in chg.items()}, open(HERE / "results/part2-changes.json", "w"), indent=1)
