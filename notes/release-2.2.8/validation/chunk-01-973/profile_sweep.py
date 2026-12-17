#!/usr/bin/env python3
"""CLI-only W123/W128 sweep of every fixture on all five dialect profiles (fixed binary), compared with tcl8.6."""
import json, tempfile
from multiprocessing import Pool
from pathlib import Path
from core import *
MAN = json.load(open(HERE / "fx/manifest.json"))
PROFS = ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"]
def job(f):
    out = {}
    with tempfile.TemporaryDirectory(dir=str(SCR)) as tmp:
        root = Path(tmp) / "w"
        for p in PROFS:
            ps = workspace(f["files"], p, root)
            by = {q.relative_to(root).as_posix(): q for q in ps}
            d = run_cli(BINS["fixed"][0], [by[n] for n in f["order"]], p, root)
            out[p] = sorted((x["file"], x["code"], x["line1"], x["col1"]) for x in d if x["code"] in ("W123", "W128"))
    return f["name"], out
if __name__ == "__main__":
    with Pool(4) as pool: res = dict(pool.map(job, MAN))
    json.dump(res, open(HERE / "results/profile-sweep-fixed-cli.json", "w"), indent=1)
    diff = {n: {p: v for p, v in o.items() if v != o["tcl8.6"]} for n, o in res.items()}
    diff = {n: d for n, d in diff.items() if d}
    print(len(res), "fixtures;", len(diff), "differ from tcl8.6 on some profile")
    for n, d in sorted(diff.items()): print(n, {p: sorted(set(v) ^ set(res[n]["tcl8.6"]))[:4] for p, v in d.items()})
