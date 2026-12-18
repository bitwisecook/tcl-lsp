#!/usr/bin/env python3
"""Run every repros/*.tcl: tclsh orig, then tcl opt (base, fixed) + tclsh on each, per dialect 8.4/8.6; minify for r13."""
import os, subprocess, glob, json
from concurrent.futures import ThreadPoolExecutor
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
env = dict(os.environ, LC_ALL="C.UTF-8")
B = {"fixed": "/home/user/rc4/target/debug/tcl", "base": "/home/user/rc3/target/debug/tcl"}
os.makedirs(ROOT + "/repros/out", exist_ok=True)
def tcl(v, p):
    r = subprocess.run([os.path.expanduser(f"~/.local/bin/tclsh{v}"), p], capture_output=True, env=env, timeout=30)
    return (r.stdout.decode() + r.stderr.decode()).strip().split("\n")[0] + f" [rc={r.returncode}]"
jobs = [(f, b, d) for f in sorted(glob.glob(ROOT + "/repros/r*.tcl")) for b in B for d in ("8.4", "8.6")]
def run(j):
    f, b, d = j; n = os.path.basename(f)[:-4]
    o = f"{ROOT}/repros/out/{n}.{b}.{d}.opt.tcl"
    r = subprocess.run([B[b], "opt", "--dialect", "tcl" + d, f], capture_output=True, env=env)
    open(o, "wb").write(r.stdout)
    mo = f"{ROOT}/repros/out/{n}.{b}.{d}.minc.tcl"
    r = subprocess.run([B[b], "minify", "--compact", "--dialect", "tcl" + d, f], capture_output=True, env=env)
    open(mo, "wb").write(r.stdout)
    return (n, b, d, tcl(d, f), tcl(d, o), tcl(d, mo), sorted(set(__import__("re").findall(r"# (O\d{3})", r.stdout.decode() and open(o).read()))))
with ThreadPoolExecutor(10) as ex: res = list(ex.map(run, jobs))
with open(ROOT + "/repros/RESULTS.tsv", "w") as fh:
    fh.write("repro\tbin\tdialect\ttclsh_original\ttclsh_after_opt\ttclsh_after_minify_compact\tocodes\n")
    for r in sorted(res): fh.write("\t".join(map(str, r[:6])) + "\t" + " ".join(r[6]) + "\n")
print("done")
