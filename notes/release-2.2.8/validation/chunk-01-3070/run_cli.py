#!/usr/bin/env python3
"""CLI diag for every fixture x profile x bin (each fixture in its own temp dir). -> results/cli.jsonl"""
import json, shutil, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from core import *
man = json.load(open(HERE/"fx/manifest.json"))
profs = ["tcl8.4","tcl8.5","tcl8.6","tcl9.0","tcl9.1"]
def task(a):
    f, prof, b = a
    with tempfile.TemporaryDirectory(dir=str(SCR)) as tmp:
        root = Path(tmp)
        paths = workspace({f["name"]+".tcl": (HERE/"fx"/(f["name"]+".tcl")).read_text()}, prof, root)
        try:
            d = run_cli(BINS[b][0], paths, prof, root)
        except Exception as e:
            return {"fixture": f["name"], "profile": prof, "bin": b, "error": repr(e)}
    return {"fixture": f["name"], "profile": prof, "bin": b, "diags": d}
jobs = [(f, p, b) for f in man for p in profs for b in ("fixed", "base")]
with open(HERE/"results/cli.jsonl", "w") as fh, ThreadPoolExecutor(12) as ex:
    for i, r in enumerate(ex.map(task, jobs)):
        fh.write(json.dumps(r)+"\n")
        if i % 200 == 0: print(i, flush=True)
