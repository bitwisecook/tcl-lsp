#!/usr/bin/env python3
"""Phase A: run tcl opt / minify / minify --compact over fixture batches on both binaries."""
import os, sys, subprocess, glob, time, re
from concurrent.futures import ThreadPoolExecutor
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FX = sorted(glob.glob(ROOT + "/fixtures/fx_*.tcl"))
BINS = {"fixed": "/home/user/rc4/target/debug/tcl", "base": "/home/user/rc3/target/debug/tcl"}
DIALECTS = ["8.4", "8.5", "8.6", "9.0", "9.1"]
MODES = {"opt": ["opt"], "min": ["minify"], "minc": ["minify", "--compact"]}
BOUNDS = [(1, 250), (251, 500), (501, 750), (751, 921), (922, 5000)]
RAW = ROOT + "/results/raw"
os.makedirs(RAW, exist_ok=True)
env = dict(os.environ, LC_ALL="C.UTF-8")
jobs = []
for b in BINS:
    for m in MODES:
        for d in DIALECTS:
            for bi, (lo, hi) in enumerate(BOUNDS):
                jobs.append((b, m, d, bi, [f for f in FX if lo <= int(re.search(r'fx_(\d+)', f).group(1)) <= hi]))
# priority: opt first
if os.environ.get('ONLYB'): jobs=[j for j in jobs if j[3]==int(os.environ['ONLYB'])]
jobs.sort(key=lambda j: (list(MODES).index(j[1]), j[2], j[0], j[3]))
def run(j):
    b, m, d, k, files = j
    base = f"{RAW}/{b}_{m}_{d}_b{k}"
    if os.path.exists(base + ".rc"): return
    t0 = time.time()
    cmd = ["nice", BINS[b]] + MODES[m] + ["--dialect", "tcl" + d] + files
    try:
        p = subprocess.run(cmd, capture_output=True, env=env, timeout=3000)
        open(base + ".out", "wb").write(p.stdout); open(base + ".err", "wb").write(p.stderr)
        open(base + ".rc", "w").write("%d %.1f\n" % (p.returncode, time.time() - t0))
    except subprocess.TimeoutExpired:
        open(base + ".rc", "w").write("TIMEOUT %.1f\n" % (time.time() - t0))
    print(base, open(base + ".rc").read().strip(), flush=True)
with ThreadPoolExecutor(int(os.environ.get("JOBS", "3"))) as ex:
    list(ex.map(run, jobs))
print("ALLDONE")
