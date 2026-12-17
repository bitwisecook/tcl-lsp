#!/usr/bin/env python3
"""Differential validation of #3080 / PR #3086: fx/*.tcl x 5 releases x 5 profiles.
Compares stdout, stderr (line numbers normalised, strict flag kept) and exit status of the original
and the optimised script on the matching tclsh. Also runs the pre-fix build (PRE) to say which failures are new.
Env: TCL_BIN, PRE_BIN (optional), OUT (results path)."""
import json, os, re, subprocess, sys, tempfile, shutil, collections
from concurrent.futures import ThreadPoolExecutor
HERE = os.path.dirname(os.path.abspath(__file__))
BIN = os.environ.get("TCL_BIN", "/home/user/rc/target/debug/tcl")
PRE = os.environ.get("PRE_BIN", "/tmp/claude-0/s/252694261972/scratchpad/tcl-pre3072")
BINDIR = os.path.expanduser("~/.local/bin")
REL = ["8.4", "8.5", "8.6", "9.0", "9.1"]
PROFS = ["readability", "standard", "full", "aggressive", "default"]
nl = lambda t: re.sub(r"line \d+", "line N", t)

def run(cmd, cwd):
    try:
        p = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, timeout=20)
    except subprocess.TimeoutExpired:
        return "", "TIMEOUT", -9
    return p.stdout, p.stderr, p.returncode

def one(binary, w, rel, prof, ref):
    cmd = [binary, "opt"] + ([] if prof == "default" else ["--profile", prof]) + ["--dialect", "tcl" + rel, "orig.tcl"]
    raw, oerr, orc = run(cmd, w)
    opt = "".join(l for l in raw.splitlines(True) if not l.startswith("#"))
    rew = re.findall(r"^# (O\d+)", raw, re.M)
    tag = os.path.basename(binary)
    open(os.path.join(w, "opt-%s.tcl" % tag), "w").write(opt)
    b = run([os.path.join(BINDIR, "tclsh" + rel), "opt-%s.tcl" % tag], w)
    berr = b[1].replace("opt-%s.tcl" % tag, "orig.tcl")
    a = ref
    strict = a[0] == b[0] and a[1] == berr and a[2] == b[2]
    ok = a[0] == b[0] and nl(a[1]) == nl(berr) and a[2] == b[2] and orc == 0
    return dict(ok=ok, strict_ok=strict, rewrites=rew, changed=bool(rew), opt=dict(out=b[0], err=berr, rc=b[2]), cli_rc=orc, opt_source=opt)

def main():
    fxdir = os.path.join(HERE, "fx")
    fixtures = sorted(f for f in os.listdir(fxdir) if f.endswith(".tcl"))
    if os.environ.get("FILTER"):  # regex on fixture name, for partial reruns (merge results by hand)
        fixtures = [f for f in fixtures if re.search(os.environ["FILTER"], f)]
    scratch = tempfile.mkdtemp(prefix="v3080-")
    have_pre = os.path.exists(PRE) and os.environ.get("NOPRE") != "1"
    def case(fx, rel):
        w = os.path.join(scratch, fx[:-4], rel); os.makedirs(w)
        shutil.copy(os.path.join(fxdir, fx), os.path.join(w, "orig.tcl"))
        ref = run([os.path.join(BINDIR, "tclsh" + rel), "orig.tcl"], w)
        out = []
        for prof in PROFS:
            r = one(BIN, w, rel, prof, ref)
            r.update(fixture=fx, release=rel, profile=prof, orig=dict(out=ref[0], err=ref[1], rc=ref[2]))
            if have_pre:
                p = one(PRE, w, rel, prof, ref)
                r["pre"] = dict(ok=p["ok"], rewrites=p["rewrites"], opt=p["opt"])
            out.append(r)
        return out
    jobs = []
    for fx in fixtures:
        src = open(os.path.join(fxdir, fx)).read()
        m = re.search(r"^# min (\d\.\d)", src, re.M)
        minv = m.group(1) if m else "8.4"
        for rel in REL:
            if float(rel) >= float(minv):
                jobs.append((fx, rel))
    with ThreadPoolExecutor(int(os.environ.get("JOBS", "8"))) as ex:
        results = [r for rs in ex.map(lambda j: case(*j), jobs) for r in rs]
    mism = [r for r in results if not r["ok"]]
    out = os.environ.get("OUT", os.path.join(HERE, "results.json"))
    json.dump(dict(binary=BIN, mtime=os.path.getmtime(BIN), pre=PRE if have_pre else None, total=len(results),
                   mismatches=len(mism), strict_only_diffs=sum(1 for r in results if r["ok"] and not r["strict_ok"]),
                   pre_mismatches=sum(1 for r in results if "pre" in r and not r["pre"]["ok"]),
                   results=results), open(out, "w"), indent=1)
    print("total=%d mismatches=%d pre_mismatches=%d" % (len(results), len(mism), sum(1 for r in results if "pre" in r and not r["pre"]["ok"])))
    for r in mism:
        print("MISMATCH", r["fixture"], r["release"], r["profile"], r["rewrites"], "pre_ok=%s" % r.get("pre", {}).get("ok"),
              repr(r["orig"]["out"]), "->", repr(r["opt"]["out"]), repr(r["opt"]["err"][:80]))
    shutil.rmtree(scratch)
main()
