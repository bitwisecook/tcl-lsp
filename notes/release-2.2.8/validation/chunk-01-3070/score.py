#!/usr/bin/env python3
"""Score diagnostics per site (TP/TN/FP/FN/IND) and navigation per site, fixed vs baseline.
Inputs: fx/manifest.json, results/truth.json, results/cli.jsonl, results/lsp-<profile>.jsonl
Outputs: results/diag-rows.json, results/nav-rows.json, results/summary.md (+ prints)"""
import json, re, sys, collections
from pathlib import Path
HERE = Path(__file__).resolve().parent
man = {m["name"]: m for m in json.load(open(HERE/"fx/manifest.json"))}
truth = json.load(open(HERE/"results/truth.json"))
PROFS = ["tcl8.4","tcl8.5","tcl8.6","tcl9.0","tcl9.1"]
OLD = ("tcl8.4","tcl8.5")

def is_builtin_val(t):
    return t["val"] == "101" or t["val"].startswith("bad field specifier")

def site_truth(fx, prof, sid):
    t = truth[fx][prof]["sites"].get(sid)
    if not t: return None
    # last execution wins; remember if executions disagree
    last = t[-1]
    last = dict(last); last["varies"] = len({(x["orc"], x["origin"]) for x in t}) > 1
    return last

def expected_diag(fx, prof, sid, site):
    """returns dict code->bool expected (True/False) or None when indeterminate"""
    t = site_truth(fx, prof, sid)
    if t is None: return None
    if t["varies"]: return None
    exp = {}
    if site["kind"] == "S":
        missing = t["rc"] == 1 and t["val"].startswith("invalid command name")
        exp["W138"] = bool(is_builtin_val(t) and prof in OLD)
        exp["W123"] = missing
    else:
        cmd = site["cmd"]
        # ensemble-call T sites (cmd + subcommand) are not scored for W123
        qualified = "::" in cmd
        if not qualified:
            exp["W123"] = (t["orc"] == 1)
    return exp

def diags_on_line(diags, line1):
    return [d for d in diags if d["line1"] == line1]

def load_cli():
    out = {}
    for l in open(HERE/"results/cli.jsonl"):
        r = json.loads(l)
        out[(r["fixture"], r["profile"], r["bin"])] = r
    return out

def classify(exp, found):
    if exp is None: return "IND"
    return ("TP" if found else "FN") if exp else ("FP" if found else "TN")

def score_diag(source, getdiags, profs):
    rows = []
    for fx, m in man.items():
        for prof in profs:
            for b in ("fixed", "base"):
                diags = getdiags(fx, prof, b)
                if diags is None: continue
                for sid, s in m["sites"].items():
                    exp = expected_diag(fx, prof, sid, s)
                    on = diags_on_line(diags, s["line1"])
                    for code in ("W138", "W123"):
                        if code == "W138" and s["kind"] != "S": continue
                        if code == "W123" and s["kind"] == "T" and "::" in s["cmd"]: continue
                        e = None if exp is None else exp.get(code)
                        if e is None and exp is not None: continue
                        found = any(d["code"] == code for d in on)
                        rows.append({"src": source, "fixture": fx, "profile": prof, "bin": b, "site": sid, "kind": s["kind"], "code": code,
                                     "expected": e, "found": found, "cls": classify(e, found), "line1": s["line1"]})
    return rows

def hover_kind(h):
    if h is None: return ("none", None)
    if "built-in command" in h or "built-in" in h.split("\n")[0]: return ("builtin", None)
    m = re.search(r"proc\s+(\S+)", h)
    if m: return ("proc", m.group(1))
    return ("other", h[:60])

def nav_expect(fx, prof, sid, s):
    t = site_truth(fx, prof, sid)
    if t is None or t["varies"]: return None
    tags = man[fx]["tags"]
    if t["orc"] == 1: return {"kind": "none"}
    o = t["origin"]
    if s["kind"] == "S" and is_builtin_val(t): return {"kind": "builtin", "origin": o}
    if o in tags: return {"kind": "proc", "origin": o, "line": tags[o]}
    return None

def score_nav(prof):
    rows = []
    f = HERE/f"results/lsp-{prof}.jsonl"
    if not f.exists(): return rows
    for l in open(f):
        r = json.loads(l)
        if "error" in r: continue
        fx = r["fixture"]
        for sid, s in man[fx]["sites"].items():
            e = nav_expect(fx, prof, sid, s)
            n = r["nav"].get(sid)
            if e is None or n is None:
                continue
            deflines = sorted({x[1] for x in n["definition"]})
            hk, hn = hover_kind(n["hover"])
            if e["kind"] == "proc":
                def_ok = deflines == [e["line"]]
                hov_ok = hk == "proc" and hn is not None and hn.lstrip(":") == e["origin"].lstrip(":")
                hov_loose = hk == "proc"
            elif e["kind"] == "builtin":
                def_ok = deflines == []
                hov_ok = hk == "builtin"; hov_loose = hov_ok
            else:
                def_ok = deflines == []
                hov_ok = hk in ("none",); hov_loose = hov_ok
            rows.append({"fixture": fx, "profile": prof, "bin": r["bin"], "site": sid, "expect": e, "def": deflines, "hover_kind": hk, "hover_name": hn,
                         "def_ok": def_ok, "hover_ok": hov_ok, "hover_loose": hov_loose})
    return rows

def tally(rows, keyf):
    c = collections.defaultdict(collections.Counter)
    for r in rows: c[keyf(r)][r["cls"]] += 1
    return c

if __name__ == "__main__":
    cli = load_cli()
    def get_cli(fx, prof, b):
        r = cli.get((fx, prof, b)); return None if r is None or "error" in r else r["diags"]
    drows = score_diag("cli", get_cli, PROFS)
    lsp_rows = []
    for prof in PROFS:
        f = HERE/f"results/lsp-{prof}.jsonl"
        if not f.exists(): continue
        d = {}
        for l in open(f):
            r = json.loads(l)
            if "error" not in r: d[(r["fixture"], r["bin"])] = r["lsp"]
        lsp_rows += score_diag("lsp", lambda fx, p, b, d=d, prof=prof: d.get((fx, b)) if p == prof else None, [prof])
    nrows = []
    for prof in PROFS: nrows += score_nav(prof)
    json.dump(drows + lsp_rows, open(HERE/"results/diag-rows.json", "w"))
    json.dump(nrows, open(HERE/"results/nav-rows.json", "w"))
    lines = []
    for src in ("cli", "lsp"):
        for code in ("W138", "W123"):
            for b in ("fixed", "base"):
                sel = [r for r in drows + lsp_rows if r["src"] == src and r["code"] == code and r["bin"] == b]
                if not sel: continue
                c = collections.Counter(r["cls"] for r in sel)
                lines.append(f"{src} {code} {b}: " + " ".join(f"{k}={c.get(k,0)}" for k in ("TP","TN","FP","FN","IND")))
    for b in ("fixed", "base"):
        sel = [r for r in nrows if r["bin"] == b]
        if sel:
            lines.append(f"nav {b}: sites={len(sel)} def_ok={sum(r['def_ok'] for r in sel)} hover_ok={sum(r['hover_ok'] for r in sel)} hover_loose={sum(r['hover_loose'] for r in sel)}")
    print("\n".join(lines))
