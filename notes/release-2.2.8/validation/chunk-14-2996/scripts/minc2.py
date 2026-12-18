#!/usr/bin/env python3
"""`tcl minify --compact` is all-or-nothing per input set: a single eval/uplevel/upvar/info-using proc disables compaction
for every file passed in the same invocation (observed: fx_0690 compacts alone, not next to fx_0692).  So the 250-file
batches in transform.py did not exercise compaction.  This re-runs --compact on poison-free sets, bisecting any set in which
no file changed relative to plain minify, down to single files."""
import os, re, sys, glob, json, subprocess
from concurrent.futures import ThreadPoolExecutor
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
env = dict(os.environ, LC_ALL="C.UTF-8")
BINS = {"fixed": "/home/user/rc4/target/debug/tcl", "base": "/home/user/rc3/target/debug/tcl"}
DIAL = sys.argv[1].split(",")
IDS = sorted(int(re.search(r"fx_(\d+)", f).group(1)) for f in glob.glob(ROOT + "/fixtures/fx_*.tcl"))
SENT = re.compile(r"@@FXEND_(\d+)@@")
POISON = re.compile(r"\b(eval|uplevel|upvar|info|trace|apply)\b")
def text(i):
    t = open(f"{ROOT}/fixtures/fx_{i:04d}.tcl", encoding="utf-8").read()
    return "\n".join(l for l in t.split("\n") if not l.startswith("namespace eval a::b::c") and not l.startswith("#"))
PRIO = set(eval(open(ROOT + "/results/minc_priority_ids.json").read()))  # poison-free AND a local/param name longer than 1 byte
cand = [i for i in IDS if i in PRIO]
pois = [i for i in IDS if i not in set(cand)]
def split(raw):
    res = {}; prev = 0
    for m in SENT.finditer(raw):
        res[int(m.group(1))] = raw[prev:m.end()].lstrip(";\n ")
        n = m.end()
        while n < len(raw) and raw[n] in ";\n ": n += 1
        prev = n
    return res
def minfile(b, d, i):
    return open(f"{ROOT}/results/out/{b}/min/{d}/fx_{i:04d}.tcl", encoding="utf-8").read().strip()
log = []
def run(b, d, ids, depth=0):
    files = [f"{ROOT}/fixtures/fx_{i:04d}.tcl" for i in ids]
    out = subprocess.run([BINS[b], "minify", "--compact", "--dialect", "tcl" + d] + files, capture_output=True, env=env).stdout.decode("utf-8", "replace")
    res = split(out)
    changed = [i for i in ids if i in res and res[i].strip() != minfile(b, d, i)]
    if not changed and len(ids) > 1:
        h = len(ids) // 2
        a = run(b, d, ids[:h], depth + 1); c = run(b, d, ids[h:], depth + 1)
        a.update(c); return a
    return {i: (res.get(i), i in changed) for i in ids}
jobs = []
for k in range(0, len(cand), 30):
    for d in DIAL:
        for b in BINS:
            jobs.append((b, d, cand[k:k + 30]))
def go(j):
    b, d, ids = j
    r = run(b, d, ids)
    od = f"{ROOT}/results/out/{b}/minc/{d}"; os.makedirs(od, exist_ok=True)
    for i, (t, ch) in r.items():
        if t is not None: open(f"{od}/fx_{i:04d}.tcl", "w", encoding="utf-8").write(t + "\n")
    return b, d, {i: ch for i, (t, ch) in r.items()}
with ThreadPoolExecutor(6) as ex: res = list(ex.map(go, jobs))
comp = {}
for b, d, m in res:
    for i, ch in m.items(): comp[f"{i}|{b}|{d}"] = ch
# poison set: compaction disabled -> copy plain minify result (checked on a sample separately)
for b in BINS:
    for d in DIAL:
        od = f"{ROOT}/results/out/{b}/minc/{d}"
        for i in pois:
            open(f"{od}/fx_{i:04d}.tcl", "w", encoding="utf-8").write(minfile(b, d, i) + "\n"); comp[f"{i}|{b}|{d}"] = None
json.dump({"candidates": cand, "poison_regex": pois, "compacted": comp}, open(ROOT + f"/results/minc2_{'-'.join(DIAL)}.json", "w"))
print("candidates (compaction possible)", len(cand), "poison-regex", len(pois), "compacted cells", sum(1 for v in comp.values() if v), "of", sum(1 for v in comp.values() if v is not None))
