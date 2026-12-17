#!/usr/bin/env python3
"""Differential run: fx/*.tcl x 5 releases x 5 profiles, rc binary vs tclsh.
usage: run.py [--pre] ; writes results.json (rc) or results-pre.json (--pre, mismatching fixtures only)."""
import os, re, subprocess, sys, json, glob, tempfile
from concurrent.futures import ThreadPoolExecutor
HERE = os.path.dirname(os.path.abspath(__file__))
RC = "/home/user/rc/target/debug/tcl"
PRE = "/tmp/claude-0/s/252694261972/scratchpad/tcl-pre3072"
REL = ["8.4", "8.5", "8.6", "9.0", "9.1"]
PROF = ["readability", "standard", "full", "aggressive", "default"]
pre = "--pre" in sys.argv or "--pre-all" in sys.argv
all_ = "--pre-all" in sys.argv
binary = PRE if pre else RC
work = tempfile.mkdtemp(prefix="v2410-", dir="/tmp/claude-0/s/252694261972/scratchpad")
home = os.path.expanduser("~/.local/bin")

def sh(cmd, cwd=None, t=60):
    try:
        p = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, timeout=t)
        return p.stdout, p.stderr, p.returncode
    except subprocess.TimeoutExpired:
        return "", "TIMEOUT", 124

def run_tcl(rel, d, fname):
    return sh([f"{home}/tclsh{rel}", fname], cwd=d)

orig_cache = {}
def orig(fx, rel):
    k = (fx, rel)
    if k not in orig_cache:
        d = f"{work}/{fx}/{rel}"; os.makedirs(d, exist_ok=True)
        open(f"{d}/orig.tcl", "w").write(open(f"{HERE}/fx/{fx}.tcl").read())
        orig_cache[k] = run_tcl(rel, d, "orig.tcl")
    return orig_cache[k]

def one(job):
    fx, rel, prof = job
    o = orig(fx, rel)
    d = f"{work}/{fx}/{rel}/{prof}"; os.makedirs(d, exist_ok=True)
    src = f"{HERE}/fx/{fx}.tcl"
    cmd = [binary, "opt", "--dialect", f"tcl{rel}", src]
    if prof != "default":
        cmd[2:2] = ["--profile", prof]
    out, err, rc = sh(cmd, t=120)
    open(f"{d}/opt.raw", "w").write(out)
    body = "".join(l for l in out.splitlines(True) if not l.startswith("#"))
    open(f"{d}/opt.tcl", "w").write(body)
    rw = len(re.findall(r"^# O\d+", out, re.M))
    n = run_tcl(rel, d, "opt.tcl")
    nerr = n[1].replace("opt.tcl", "orig.tcl")
    ok = (o[0] == n[0] and o[1] == nerr and o[2] == n[2] and rc == 0)
    return dict(fx=fx, rel=rel, prof=prof, ok=ok, rewrites=rw, opt_rc=rc, opt_err=err[:300],
                exp=dict(out=o[0], err=o[1], rc=o[2]), got=dict(out=n[0], err=nerr, rc=n[2]), opt_src=body)

fxs = sorted(os.path.basename(f)[:-4] for f in glob.glob(f"{HERE}/fx/*.tcl"))
if pre and not all_:
    prev = json.load(open(f"{HERE}/results.json"))
    bad = sorted({r["fx"] for r in prev["rows"] if not r["ok"]})
    fxs = bad
jobs = [(f, r, p) for f in fxs for r in REL for p in PROF]
for f in fxs:
    for r in REL: orig(f, r)
with ThreadPoolExecutor(4) as ex:
    rows = list(ex.map(one, jobs))
res = dict(binary=binary, binary_mtime=os.path.getmtime(binary), fixtures=len(fxs), total=len(rows),
           match=sum(r["ok"] for r in rows), mismatch=sum(not r["ok"] for r in rows), rows=rows)
name = ("results-pre-all.json" if all_ else "results-pre.json") if pre else "results.json"
json.dump(res, open(f"{HERE}/{name}", "w"), indent=1)
print(name, "fixtures", len(fxs), "total", res["total"], "match", res["match"], "mismatch", res["mismatch"])
for r in rows:
    if not r["ok"]: print("MISMATCH", r["fx"], r["rel"], r["prof"])
print("workdir", work)
