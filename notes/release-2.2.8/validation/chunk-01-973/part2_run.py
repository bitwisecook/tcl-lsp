#!/usr/bin/env python3
"""Run the part-2 suite: for each fixture x profile x binary -> CLI diag, settled LSP diag, nav, plus tclsh truth.
Usage: part2_run.py OUT.jsonl [--only SUBSTR] [--profiles tcl8.6,tcl9.1] [--bins fixed,base] [-j 4]
Raw rows only; scoring is part2_score.py."""
import argparse, json, sys, tempfile, shutil, re, traceback
from multiprocessing import Pool
from pathlib import Path
from core import *

MAN = json.load(open(HERE / "fx/manifest.json"))

def site_cursor(fx, sid, s, texts):
    """0-based line/col of the call head after `mark N name;`."""
    text = texts[s["file"]].split("\n")[s["line1"] - 1]
    semi = text.index(";") + 1
    name = s["name"]
    m = re.compile(r"(?<![\w:$])" + re.escape(name) + r"(?![\w:])").search(text, semi)
    i = m.start() if m else text.find(name, semi)
    if i < 0:
        i = semi + 1
        name = "x" * 2
    return s["line1"] - 1, i + (len(name) // 2 if len(name) > 1 else 0)

def task(args):
    fxd, prof, bname = args
    key = f"{fxd['name']}|{prof}|{bname}"
    try:
        tcl_bin, server = BINS[bname]
        with tempfile.TemporaryDirectory(dir=str(SCR)) as tmp:
            root = Path(tmp) / "ws"
            paths = workspace(fxd["files"], prof, root)
            byname = {p.relative_to(root).as_posix(): p for p in paths}
            # CLI: all files in one run, and each main file alone
            cli_all = run_cli(tcl_bin, [byname[n] for n in fxd["order"]], prof, root)
            navs = []
            texts = fxd["files"]
            for sid, s in fxd["sites"].items():
                l0, c0 = site_cursor(fxd, sid, s, texts)
                navs.append({"id": sid, "file": s["file"], "line0": l0, "col0": c0})
            lsp = run_lsp(server, root, [byname[n] for n in fxd["order"]], navs)
        return {"key": key, "fixture": fxd["name"], "profile": prof, "bin": bname,
                "cli": cli_all, "lsp": lsp["diags"], "nav": lsp["nav"], "navpos": {n["id"]: [n["line0"], n["col0"]] for n in navs}}
    except Exception as e:
        return {"key": key, "fixture": fxd["name"], "profile": prof, "bin": bname, "error": repr(e) + traceback.format_exc()[-600:]}

def truth_task(args):
    fxd, prof = args
    root = HERE / "fx" / fxd["name"]
    t = tclsh_truth(TCLSH[prof], [(root / n).resolve() for n in fxd["order"]])
    return {"key": f"{fxd['name']}|{prof}|truth", "fixture": fxd["name"], "profile": prof, "bin": "truth", "truth": t}

if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--only", default="")
    ap.add_argument("--profiles", default="tcl8.6,tcl9.1")
    ap.add_argument("--bins", default="fixed,base")
    ap.add_argument("-j", type=int, default=4)
    ns = ap.parse_args()
    out = Path(ns.out)
    done = set()
    if out.exists():
        for l in out.read_text().splitlines():
            r = json.loads(l)
            if "error" not in r: done.add(r["key"])
    fxs = [f for f in MAN if ns.only in f["name"]]
    profs = ns.profiles.split(","); bins = ns.bins.split(",")
    jobs = [(f, p, b) for f in fxs for p in profs for b in bins if f"{f['name']}|{p}|{b}" not in done]
    tj = [(f, p) for f in fxs for p in profs if f"{f['name']}|{p}|truth" not in done]
    with out.open("a") as fh, Pool(ns.j) as pool:
        for r in pool.imap_unordered(truth_task, tj):
            fh.write(json.dumps(r) + "\n"); fh.flush()
        n = 0
        for r in pool.imap_unordered(task, jobs):
            fh.write(json.dumps(r) + "\n"); fh.flush()
            n += 1
            if "error" in r: print("ERR", r["key"], r["error"][:200], flush=True)
            elif n % 20 == 0: print(n, "/", len(jobs), flush=True)
