#!/usr/bin/env python3
"""Settled LSP diagnostics + hover/definition at each site, per fixture x bin, one profile. -> results/lsp-<profile>.jsonl
usage: run_lsp.py PROFILE [-j N] [--only SUBSTR]"""
import argparse, json, tempfile, traceback
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from core import *
ap = argparse.ArgumentParser(); ap.add_argument("profile"); ap.add_argument("-j", type=int, default=2); ap.add_argument("--only", default=""); ap.add_argument("--bins", default="fixed,base")
ap.add_argument("--fxdir", default="fx"); ns = ap.parse_args(); FXD = ns.fxdir
man = json.load(open(HERE/"fx/manifest.json"))
out = HERE/f"results/lsp-{ns.profile}.jsonl"
done = set()
if out.exists():
    for l in out.read_text().splitlines():
        r = json.loads(l)
        if "error" not in r: done.add((r["fixture"], r["bin"]))
def cursor(line, sid, site):
    if site["kind"] == "S": key = "{format %b"
    else: key = "{" + site["cmd"] + (" " if False else "")
    i = line.index(key) + 1
    return i + 1 if len(site["cmd"]) > 1 else i
def task(a):
    f, b = a
    try:
        with tempfile.TemporaryDirectory(dir=str(SCR)) as tmp:
            root = Path(tmp)
            text = (HERE/FXD/(f["name"]+".tcl")).read_text()
            paths = workspace({f["name"]+".tcl": text}, ns.profile, root)
            lines = text.split("\n")
            navs = []
            for sid, s in f["sites"].items():
                l = lines[s["line1"]-1]
                navs.append({"id": sid, "file": f["name"]+".tcl", "line0": s["line1"]-1, "col0": cursor(l, sid, s)})
            res = run_lsp(BINS[b][1], root, paths, navs)
        return {"fixture": f["name"], "bin": b, "profile": ns.profile, "lsp": res["diags"][f["name"]+".tcl"], "nav": res["nav"]}
    except Exception as e:
        return {"fixture": f["name"], "bin": b, "profile": ns.profile, "error": repr(e)+traceback.format_exc()[-400:]}
jobs = [(f, b) for f in man if ns.only in f["name"] for b in ns.bins.split(",") if (f["name"], b) not in done]
with open(out, "a") as fh, ThreadPoolExecutor(ns.j) as ex:
    for i, r in enumerate(ex.map(task, jobs)):
        fh.write(json.dumps(r, default=list)+"\n"); fh.flush()
        if "error" in r: print("ERR", r["fixture"], r["bin"], r["error"][:200], flush=True)
        elif i % 10 == 0: print(i, len(jobs), flush=True)
