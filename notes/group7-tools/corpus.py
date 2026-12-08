#!/usr/bin/env python3
"""Compare `tcl diag --json` and `tcl opt --profile full` between two binaries over a corpus.

usage: corpus.py BASE FIX OUTDIR [--jobs N] [--roots DIR...]
Writes OUTDIR/summary.json and per-file diffs for any file whose output differs.
"""
import argparse
import concurrent.futures as cf
import difflib
import hashlib
import json
import os
import subprocess
from pathlib import Path

ROOTS = [
    "tmp/tcl8.4.20/tests", "tmp/tcl8.5.19/tests", "tmp/tcl8.6.18/tests",
    "tmp/tcl9.0.5/tests", "tmp/tcl9.1.0/tests", "tmp/tcllib-2.0",
]


def files(roots):
    out = []
    for r in roots:
        for p in sorted(Path(r).rglob("*")):
            if p.suffix in (".tcl", ".test") and p.is_file():
                out.append(str(p))
    return out


def run(cmd):
    try:
        p = subprocess.run(cmd, capture_output=True, timeout=300,
                           env={**os.environ, "LC_ALL": "C.UTF-8", "NO_COLOR": "1"})
        return p.returncode, p.stdout.decode("utf-8", "replace"), p.stderr.decode("utf-8", "replace")
    except subprocess.TimeoutExpired:
        return "timeout", "", ""


def one(args):
    base, fix, path = args
    res = {"file": path}
    for kind, tail in (("diag", ["diag", "--json", path]), ("opt", ["opt", path, "--profile", "full"])):
        b = run([base] + tail)
        f = run([fix] + tail)
        res[kind] = b == f
        if b != f:
            res[kind + "_diff"] = "".join(difflib.unified_diff(
                b[1].splitlines(True), f[1].splitlines(True), "base", "fix", n=2))[:20000]
            res[kind + "_codes"] = [b[0], f[0]]
            res[kind + "_stderr"] = [b[2][-500:], f[2][-500:]]
    return res


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("base")
    ap.add_argument("fix")
    ap.add_argument("out")
    ap.add_argument("--jobs", type=int, default=3)
    ap.add_argument("--roots", nargs="*", default=ROOTS)
    a = ap.parse_args()
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    fl = files(a.roots)
    diffs = []
    done = 0
    with cf.ThreadPoolExecutor(a.jobs) as ex:
        for r in ex.map(one, [(a.base, a.fix, f) for f in fl]):
            done += 1
            if not (r["diag"] and r["opt"]):
                diffs.append(r)
                name = hashlib.sha1(r["file"].encode()).hexdigest()[:10]
                (out / f"{name}.json").write_text(json.dumps(r, indent=1))
            if done % 100 == 0:
                print(f"{done}/{len(fl)} differing={len(diffs)}", flush=True)
    summary = {"base": a.base, "fix": a.fix, "files": len(fl),
               "diag_differs": [d["file"] for d in diffs if not d["diag"]],
               "opt_differs": [d["file"] for d in diffs if not d["opt"]]}
    (out / "summary.json").write_text(json.dumps(summary, indent=1))
    print(json.dumps({k: (v if not isinstance(v, list) else len(v)) for k, v in summary.items()}))


if __name__ == "__main__":
    main()
