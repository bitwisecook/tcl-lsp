#!/usr/bin/env python3
"""Check that batching many files into one `tcl opt/minify` call does not change per-file output (cross-file interaction)."""
import subprocess, os, random, re
from concurrent.futures import ThreadPoolExecutor
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
env = dict(os.environ, LC_ALL="C.UTF-8")
B = {"fixed": "/home/user/rc4/target/debug/tcl", "base": "/home/user/rc3/target/debug/tcl"}
random.seed(7)
ids = [89, 265, 585, 745, 754, 922, 943, 828, 816, 902] + random.sample(range(1, 1029), 14)
jobs = [(i, b, m, d) for i in ids for b in ("fixed", "base") for m, d in (("opt", "8.6"), ("minc", "8.4"))]
def run(j):
    i, b, m, d = j
    f = f"{ROOT}/fixtures/fx_{i:04d}.tcl"
    cmd = [B[b]] + (["opt"] if m == "opt" else ["minify", "--compact"]) + ["--dialect", "tcl" + d, f]
    out = subprocess.run(cmd, capture_output=True, env=env).stdout.decode("utf-8", "replace")
    mm = re.search(r"@@FXEND_%d@@" % i, out)
    single = out[:mm.end()].lstrip(";\n ") if mm else None
    p = f"{ROOT}/results/out/{b}/{m}/{d}/fx_{i:04d}.tcl"
    batch = open(p, encoding="utf-8").read().strip()
    return (i, b, m, d, single is not None and single.strip() == batch)
with ThreadPoolExecutor(10) as ex: res = list(ex.map(run, jobs))
bad = [r for r in res if not r[4]]
print("single-vs-batch compared", len(res), "identical", len(res) - len(bad), "different", bad)
