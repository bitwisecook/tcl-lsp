#!/usr/bin/env python3
"""Chunk-10 validator: run fixtures in C tclsh 8.4-9.1, TclVM and standalone runtime.

Usage: run.py [--out results.json] GROUP=fixture.tcl ...
Each fixture is run in a fresh scratch copy (cwd = scratch dir) with a hard timeout.
A product run is compared to the C tclsh of the same release (stdout, stderr, status).
"""
import json, os, shutil, subprocess, sys, tempfile, hashlib

RC = "/home/user/rc/target/debug"
HOME = os.path.expanduser("~")
RELEASES = ["8.4", "8.5", "8.6", "9.0", "9.1"]
TIMEOUT = 15
SCRATCH = os.environ.get("V10_SCRATCH", "/tmp/claude-0/s/252694261972/scratchpad/v10/runs")


def run(cmd, cwd):
    try:
        p = subprocess.run(cmd, cwd=cwd, capture_output=True, timeout=TIMEOUT, stdin=subprocess.DEVNULL)
        return {"stdout": p.stdout.decode("utf-8", "replace"), "stderr": p.stderr.decode("utf-8", "replace"), "status": p.returncode}
    except subprocess.TimeoutExpired as e:
        return {"stdout": (e.stdout or b"").decode("utf-8", "replace"), "stderr": (e.stderr or b"").decode("utf-8", "replace"), "status": "TIMEOUT"}


import re
_OPT = re.compile(r'(bad option "[^"]*": must be )[a-z, ]*?or [a-z]+')
_EC = re.compile(r'\{TCL LOOKUP INDEX option [^{}]*\}|TCL LOOKUP INDEX option \S+')


def normalise(r):
    """Remove differences already known to predate chunk 10:
    - `interp` / child-command bad-option lists (TclVM drops aliases/target,
      standalone drops share/transfer) and their errorCode (products give NONE);
    - uncaught-error stderr format (standalone prints `error: msg`, TclVM omits
      `invoked from within "<child> eval ..."` frames): only the first stderr
      line is compared when the script exits non-zero."""
    out = {k: r[k] for k in r}
    for k in ("stdout", "stderr"):
        out[k] = _EC.sub("NONE", _OPT.sub(r"\1<LIST>", out[k]))
    if out["status"] not in (0, "TIMEOUT"):
        first = out["stderr"].splitlines()[:1]
        out["stderr"] = first[0].removeprefix("error: ") if first else ""
    return out


def classify(c, p):
    if c == p:
        return "exact"
    if normalise(c) == normalise(p):
        return "known-preexisting"
    return "mismatch"


def main(argv):
    out = "results.json"
    if argv[:1] == ["--out"]:
        out, argv = argv[1], argv[2:]
    os.makedirs(SCRATCH, exist_ok=True)
    rows = []
    for spec in argv:
        group, path = spec.split("=", 1)
        work = tempfile.mkdtemp(dir=SCRATCH)
        fx = os.path.join(work, os.path.basename(path))
        shutil.copy(path, fx)
        for rel in RELEASES:
            c = run([f"{HOME}/.local/bin/tclsh{rel}", fx], work)
            prods = {
                "TclVM": run([f"{RC}/tclvm", "--tcl-version", rel, fx], work),
                "standalone": run([f"{RC}/examples/run_script", "--tcl-version", rel, fx], work),
            }
            for name, r in prods.items():
                rows.append({"group": group, "fixture": os.path.basename(path), "release": rel, "product": name,
                             "match": r == c, "class": classify(c, r), "C": c, "product_result": r})
    bins = {}
    for b in ["tclvm", "examples/run_script"]:
        p = f"{RC}/{b}"
        st = os.stat(p)
        bins[b] = {"path": p, "mtime_utc": __import__("datetime").datetime.fromtimestamp(st.st_mtime, __import__("datetime").timezone.utc).isoformat(),
                   "sha256": hashlib.sha256(open(p, "rb").read()).hexdigest()}
    summary = {}
    for r in rows:
        s = summary.setdefault(r["group"], {"total": 0, "match": 0, "known-preexisting": 0, "mismatch": 0})
        s["total"] += 1
        s["match"] += r["match"]
        if not r["match"]:
            s[r["class"]] += 1
    json.dump({"binaries": bins, "summary": summary, "rows": rows}, open(out, "w"), indent=1)
    for g, s in summary.items():
        print(f"{g}: exact {s['match']}/{s['total']}, known-preexisting {s['known-preexisting']}, mismatch {s['mismatch']}")
    for r in rows:
        if r["class"] == "mismatch":
            print(f"MISMATCH {r['group']} {r['fixture']} {r['release']} {r['product']}")


if __name__ == "__main__":
    main(sys.argv[1:])
