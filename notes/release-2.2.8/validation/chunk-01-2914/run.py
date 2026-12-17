#!/usr/bin/env python3
"""Validation harness for #2914 / PR #3088 (chunk 01).

Usage: run.py [--tcl BIN] [--server BIN] [--out results.json] [--tag NAME]
                [--lsp-dialects tcl8.6,tcl9.1] [--only SUBSTR] [--no-lsp]
Positions in results.json are 1-based line:col for CLI, 0-based for LSP
(both recorded under explicit keys).  Fixtures come from gen.py.
"""
import argparse, json, os, shutil, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import gen

PROBE = "/home/user/tcl-lsp/.claude/skills/tcl-probe/tcl_probe.py"
DIALECTS = ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"]
TCLSH = {d: os.path.expanduser(f"~/.local/bin/tclsh{d[3:]}") for d in DIALECTS}
RECORDED = Path("/home/user/audit/notes/2914/repros")


def w210(diags):
    return sorted((d["line1"], d["col1"]) for d in diags if d["code"] == "W210" and not d.get("suppressed"))


def cli(tcl, path, dialect):
    r = subprocess.run(["python3", PROBE, "diag", str(path), "--dialect", dialect,
                        "--show-suppressed", "--tcl-bin", tcl, "--json"],
                       capture_output=True, text=True, timeout=300)
    try:
        j = json.loads(r.stdout)
    except Exception:
        return {"error": r.stdout[-300:] + r.stderr[-300:]}
    ds = j["diagnostics"]
    return {"w210_1based": w210(ds), "suppressed_w210": [d for d in ds if d["code"] == "W210" and d.get("suppressed")] and True or False,
            "codes": sorted({d["code"] for d in ds if d["code"]})}


def lsp(server, path, dialect, scratch):
    d = Path(tempfile.mkdtemp(dir=scratch))
    f = d / path.name
    shutil.copy(path, f)
    r = subprocess.run(["python3", PROBE, "lsp", "diagnostics", str(f), "--settle", "--json",
                        "--language-id", dialect, "--server-bin", server, "--server-dir", str(d)],
                       capture_output=True, text=True, timeout=300)
    try:
        j = json.loads(r.stdout)
        ds = j["result"]["diagnostics"]
    except Exception:
        return {"error": r.stdout[-300:] + r.stderr[-300:]}
    shutil.rmtree(d, ignore_errors=True)
    return {"w210_0based": sorted((x["line0"], x["col0"]) for x in ds if x["code"] == "W210"),
            "w210_1based": sorted((x["line1"], x["col1"]) for x in ds if x["code"] == "W210"),
            "publish": j["result"].get("publish")}


def native(path, dialect):
    try:
        r = subprocess.run([TCLSH[dialect], str(path)], capture_output=True, text=True, timeout=30, cwd=path.parent)
    except subprocess.TimeoutExpired:
        return {"kind": "timeout"}
    if r.returncode == 0:
        kind = "ok"
    elif 'can\'t read "absent"' in r.stderr:
        kind = "read-absent"
    else:
        kind = "other-error"
    return {"kind": kind, "rc": r.returncode, "stderr": r.stderr.strip().splitlines()[:2]}


def classify(kind, w210_list):
    """tclsh ground truth vs. analyser W210 on the `$absent` read."""
    flagged = bool(w210_list)
    if kind == "read-absent":
        return "TP" if flagged else "FN"
    if kind == "ok":
        return "FP" if flagged else "TN"
    return "IND-flagged" if flagged else "IND-silent"   # native failed for another reason


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--tcl", default="/home/user/rc/target/debug/tcl")
    ap.add_argument("--server", default="/home/user/rc/target/debug/tcl-lsp-server")
    ap.add_argument("--out", default=str(HERE / "results.json"))
    ap.add_argument("--lsp-dialects", default="tcl8.6,tcl9.1")
    ap.add_argument("--only", default="")
    ap.add_argument("--no-lsp", action="store_true")
    ap.add_argument("--recorded", action="store_true", help="Part 1: the 9 recorded fixtures, all 5 dialects, LSP too")
    ap.add_argument("--jobs", type=int, default=4)
    a = ap.parse_args()
    scratch = tempfile.mkdtemp(prefix="v2914-")
    jobs = []
    if a.recorded:
        files = {}
        for p in list(RECORDED.glob("*.tcl")) + list((RECORDED / "chunk-01").glob("*.tcl")):
            files[p.stem] = p
        lsp_d = DIALECTS
    else:
        fx = HERE / "fx"
        fx.mkdir(exist_ok=True)
        files = {}
        for n, v in gen.FIX.items():
            if any(s in n for s in a.only.split(",")):
                (fx / f"{n}.tcl").write_text(v["src"])
                files[n] = fx / f"{n}.tcl"
        lsp_d = [] if a.no_lsp else a.lsp_dialects.split(",")

    def one(args):
        n, dialect = args
        p = files[n]
        row = {"fixture": n, "dialect": dialect, "cli": cli(a.tcl, p, dialect), "native": native(p, dialect)}
        if dialect in lsp_d:
            row["lsp"] = lsp(a.server, p, dialect, scratch)
        return row

    work = [(n, d) for n in files for d in DIALECTS]
    with ThreadPoolExecutor(a.jobs) as ex:
        rows = list(ex.map(one, work))
    for r in rows:
        meta = gen.FIX.get(r["fixture"], {})
        r["intent"] = meta.get("intent")
        r["group"] = meta.get("group")
        r["cli"]["class"] = classify(r["native"]["kind"], r["cli"].get("w210_1based"))
        if "lsp" in r:
            r["lsp"]["class"] = classify(r["native"]["kind"], r["lsp"].get("w210_0based"))
            r["cli_lsp_agree"] = [(l, c) for l, c in r["cli"].get("w210_1based", [])] == \
                                 [(l + 1, c + 1) for l, c in r["lsp"].get("w210_0based", [])]
    if a.only and Path(a.out).exists():       # incremental: replace rows for the re-run fixtures
        old = [x for x in json.loads(Path(a.out).read_text()) if x["fixture"] not in files]
        rows = old + rows
    Path(a.out).write_text(json.dumps(rows, indent=1))
    from collections import Counter
    print(Counter(r["cli"]["class"] for r in rows))
    print("lsp", Counter(r["lsp"]["class"] for r in rows if "lsp" in r))
    print("disagree", sum(1 for r in rows if "lsp" in r and not r["cli_lsp_agree"]))
    shutil.rmtree(scratch, ignore_errors=True)


main()
