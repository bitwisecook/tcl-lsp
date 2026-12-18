#!/usr/bin/env python3
"""Run fixtures: CLI diag on each binary/dialect, tclsh oracle. Writes results/*.json.
Usage: run_all.py FIXDIR OUTDIR BINROOT   (BINROOT has fixed/ and base/)"""
import sys, os, json, subprocess, glob, tempfile
from concurrent.futures import ThreadPoolExecutor
fix, out, binroot = sys.argv[1:4]
os.makedirs(out, exist_ok=True)
files = sorted(glob.glob(os.path.join(fix, "*.tcl")))
DIALECTS = ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"]
TCLLIB = "/home/user/tcl-lsp/tmp/tcllib-2.0/modules"

def diag(binname, d, f):
    p = subprocess.run([f"{binroot}/{binname}/tcl", "diag", "--json", "--dialect", d, f],
                       capture_output=True, text=True, timeout=120)
    txt = p.stdout
    i = txt.find("[")
    try:
        data = json.loads(txt[i:])
        ds = data[0]["diagnostics"] if data else []
    except Exception as e:
        return {"exit": p.returncode, "error": "unparsed: " + txt[:200] + p.stderr[:200], "diags": None}
    return {"exit": p.returncode, "diags": [(x["line"], x["column"], x["severity"], x["code"], x["message"]) for x in ds]}

def oracle(v, f):
    env = dict(os.environ, TCLLIBPATH=TCLLIB)
    with tempfile.TemporaryDirectory() as td:
        try:
            p = subprocess.run([os.path.expanduser(f"~/.local/bin/tclsh{v}"), f], cwd=td, env=env,
                               capture_output=True, text=True, timeout=15, stdin=subprocess.DEVNULL)
        except subprocess.TimeoutExpired:
            return {"status": "timeout"}
    err = p.stderr.strip().splitlines()
    err = [l for l in err if not l.startswith("error reading package index")]
    return {"status": "ok" if p.returncode == 0 else "error", "exit": p.returncode,
            "first_err": err[0] if err else "", "stdout": p.stdout.strip()[:300]}

def job_oracle(f):
    return (os.path.basename(f), {v: oracle(v, f) for v in ["8.4", "8.5", "8.6", "9.0", "9.1"]})
def job_diag(a):
    b, f = a
    return (b, os.path.basename(f), {d: diag(b, d, f) for d in DIALECTS})

with ThreadPoolExecutor(8) as ex:
    orc = dict(ex.map(job_oracle, files))
    json.dump(orc, open(os.path.join(out, "oracle.json"), "w"), indent=1)
    for b in ["fixed", "base"]:
        res = {n: r for _, n, r in ex.map(job_diag, [(b, f) for f in files])}
        json.dump(res, open(os.path.join(out, f"cli-{b}.json"), "w"), indent=1)
print("done")
