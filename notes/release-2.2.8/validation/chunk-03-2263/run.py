#!/usr/bin/env python3
"""Validator for #2263 (nested unset). Standard library only.
For each fx/*.tcl x release x profile: optimise with the rc debug build, strip '#'
lines, run original and optimised on pinned tclsh, compare stdout/stderr/rc.
Error-trace normalisation: the only substitution is the script file name
(opt-<id>.tcl -> orig-<id>.tcl) in stderr; stdout and rc are compared raw.
Usage: run.py [scratch_dir] [-j N]"""
import json, os, re, subprocess, sys, shutil, hashlib
from concurrent.futures import ThreadPoolExecutor
HERE = os.path.dirname(os.path.abspath(__file__))
BIN = "/home/user/rc/target/debug/tcl"
TCLSH = os.path.expanduser("~/.local/bin/tclsh%s")
RELS = ["8.4", "8.5", "8.6", "9.0", "9.1"]
PROFS = ["readability", "standard", "full", "aggressive", "default"]
scratch = sys.argv[1] if len(sys.argv) > 1 else "/tmp/claude-0/s/252694261972/scratchpad/v2263/work"
J = int(sys.argv[3]) if len(sys.argv) > 3 and sys.argv[2] == "-j" else 4
shutil.rmtree(scratch, ignore_errors=True); os.makedirs(scratch)

def runsh(rel, path):
    p = subprocess.run([TCLSH % rel, path], capture_output=True, text=True, timeout=60, cwd=scratch)
    return p.stdout, p.stderr, p.returncode

def job(args):
    name, rel, prof = args
    src = os.path.join(HERE, "fx", name + ".tcl")
    d = os.path.join(scratch, f"{name}-{rel}-{prof}"); os.makedirs(d)
    cmd = [BIN, "opt", "--dialect", "tcl" + rel] + ([] if prof == "default" else ["--profile", prof]) + [src]
    p = subprocess.run(cmd, capture_output=True, text=True, timeout=300)
    raw = p.stdout
    opt = "\n".join(l for l in raw.splitlines() if not l.startswith("#")) + "\n"
    orig_t = os.path.join(d, "orig.tcl"); opt_t = os.path.join(d, "opt.tcl")
    shutil.copy(src, orig_t); open(opt_t, "w").write(opt)
    o = runsh(rel, orig_t); n = runsh(rel, opt_t)
    nerr = n[1].replace("opt.tcl", "orig.tcl")
    # also compare WITHOUT normalisation to show what it hides
    rewrites = re.findall(r"^# (O\d+)", raw, re.M)
    same = (o[0] == n[0], o[1] == nerr, o[2] == n[2])
    return dict(fixture=name, release=rel, profile=prof, ok=all(same), stdout_eq=same[0], stderr_eq=same[1],
                rc_eq=same[2], stderr_eq_raw=(o[1] == n[1]), opt_rc=p.returncode, rewrites=rewrites,
                orig=dict(out=o[0], err=o[1], rc=o[2]), opt=dict(out=n[0], err=nerr, rc=n[2]),
                optimised_source=opt if opt.strip() != open(src).read().strip() else None)

names = sorted(f[:-4] for f in os.listdir(os.path.join(HERE, "fx")) if f.endswith(".tcl"))
jobs = [(n, r, p) for n in names for r in RELS for p in PROFS]
with ThreadPoolExecutor(J) as ex: res = list(ex.map(job, jobs))
bad = [r for r in res if not r["ok"]]
folded = sorted({r["fixture"] for r in res if "O102" in r["rewrites"]})
out = dict(binary=BIN, binary_mtime=os.path.getmtime(BIN), total=len(res), mismatches=len(bad),
           fixtures=len(names), fixtures_with_O102=folded, results=res)
json.dump(out, open(os.path.join(HERE, "results.json"), "w"), indent=1)
print(f"total={len(res)} mismatches={len(bad)}")
for r in bad: print("MISMATCH", r["fixture"], r["release"], r["profile"], r["rewrites"])
