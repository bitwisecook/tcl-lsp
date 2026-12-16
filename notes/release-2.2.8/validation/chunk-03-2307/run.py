#!/usr/bin/env python3
"""Differential validation of #2307 / PR #3072: orig vs optimised on pinned tclsh."""
import json, os, re, subprocess, sys, tempfile, shutil
from concurrent.futures import ThreadPoolExecutor
HERE = os.path.dirname(os.path.abspath(__file__))
BIN = os.environ.get("TCL_BIN", "/home/user/rc/target/debug/tcl")
BINDIR = os.path.expanduser("~/.local/bin")
REL = ["8.4", "8.5", "8.6", "9.0", "9.1"]
PROFS = ["readability", "standard", "full", "aggressive", "default"]

def run(cmd, cwd):
    p = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, timeout=60)
    return p.stdout, p.stderr, p.returncode

def main():
    fxdir = os.path.join(HERE, "fx")
    fixtures = sorted(f for f in os.listdir(fxdir) if f.endswith(".tcl"))
    scratch = tempfile.mkdtemp(prefix="v2307-")
    def case(fx, src, rel, prof):
        w = os.path.join(scratch, fx[:-4], rel, prof); os.makedirs(w)
        shutil.copy(os.path.join(fxdir, fx), os.path.join(w, "orig.tcl"))
        cmd = [BIN, "opt"] + ([] if prof == "default" else ["--profile", prof]) + ["--dialect", "tcl" + rel, "orig.tcl"]
        raw, oerr, orc = run(cmd, w)
        opt = "".join(l for l in raw.splitlines(True) if not l.startswith("#"))
        rewrites = sorted(set(re.findall(r"^# (O\d+)", raw, re.M)))
        open(os.path.join(w, "opt.tcl"), "w").write(opt)
        a = run([os.path.join(BINDIR, "tclsh" + rel), "orig.tcl"], w)
        b = run([os.path.join(BINDIR, "tclsh" + rel), "opt.tcl"], w)
        berr = b[1].replace("opt.tcl", "orig.tcl")
        strict = a[0] == b[0] and a[1] == berr and a[2] == b[2] and orc == 0
        nl = lambda t: re.sub(r"line \d+", "line N", t)
        # error-trace line numbers shift when the optimiser drops/reflows lines: not a behaviour change
        ok = a[0] == b[0] and nl(a[1]) == nl(berr) and a[2] == b[2] and orc == 0
        return dict(fixture=fx, release=rel, profile=prof, ok=ok, strict_ok=strict, rewrites=rewrites,
                 changed=(opt.strip() != src.strip()),
                 orig=dict(out=a[0], err=a[1], rc=a[2]), opt=dict(out=b[0], err=berr, rc=b[2]),
                 opt_source=opt, opt_cli_rc=orc)
    jobs = []
    for fx in fixtures:
        src = open(os.path.join(fxdir, fx)).read()
        m = re.search(r"^# min (\d\.\d)", src, re.M)
        minv = m.group(1) if m else "8.4"
        for rel in REL:
            if float(rel) < float(minv):
                continue
            for prof in PROFS:
                jobs.append((fx, src, rel, prof))
    with ThreadPoolExecutor(8) as ex:
        results = list(ex.map(lambda j: case(*j), jobs))
    mism = [r for r in results if not r["ok"]]
    json.dump(dict(binary=BIN, mtime=os.path.getmtime(BIN), total=len(results),
                   mismatches=len(mism), results=results), open(os.path.join(HERE, "results.json"), "w"), indent=1)
    print("total=%d mismatches=%d" % (len(results), len(mism)))
    seen = set()
    for r in mism:
        k = (r["fixture"], r["orig"]["out"], r["opt"]["out"])
        print("MISMATCH", r["fixture"], r["release"], r["profile"], r["rewrites"], repr(r["orig"]["out"]), "->", repr(r["opt"]["out"]), r["opt"]["err"][:100])
    shutil.rmtree(scratch)
main()
