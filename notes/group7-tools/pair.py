#!/usr/bin/env python3
"""Paired original/optimised comparison across the pinned Tcl releases.

usage: pair.py [--tcl BIN] [--releases 8.4,8.5,...] [--profile full] FILE...

For each FILE and release: run `tcl opt --profile P --dialect tclX.Y` on the
file, strip the trailing `#` report, then run original and rewrite under
~/.local/bin/tclshX.Y twice: directly (stdout, stderr, exit status) and via a
wrapper that sources the script under catch and prints the return code and
result. Prints one row per (file, release) and exits 1 if any pair differs.
"""
import argparse
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

RELEASES = ["8.4", "8.5", "8.6", "9.0", "9.1"]
WRAPPER = 'set __c [catch {source [lindex $argv 0]} __r]\nputs "<<code=$__c result=$__r>>"\n'


def run(cmd, **kw):
    p = subprocess.run(cmd, capture_output=True, text=True, env={**os.environ, "LC_ALL": "C.UTF-8"}, **kw)
    return p.returncode, p.stdout, p.stderr


def opt(tcl, path, release, profile):
    code, out, err = run([tcl, "opt", str(path), "--profile", profile, "--dialect", f"tcl{release}"])
    if code != 0:
        raise SystemExit(f"tcl opt failed ({code}) on {path} {release}: {err}")
    body = [l for l in out.splitlines() if not l.startswith("#")]
    report = [l for l in out.splitlines() if l.startswith("#")]
    return "\n".join(body) + "\n", report


def behaviour(tclsh, script, wrapper):
    with tempfile.NamedTemporaryFile("w", suffix=".tcl", delete=False) as f:
        f.write(script)
        name = f.name
    try:
        direct = run([tclsh, name], timeout=60)
        wrapped = run([tclsh, wrapper, name], timeout=60)
    finally:
        os.unlink(name)
    norm = lambda t: t.replace(name, "<script>")
    return {"exit": direct[0], "stdout": direct[1], "stderr": norm(direct[2]), "sourced": norm(wrapped[1])}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("files", nargs="+")
    ap.add_argument("--tcl", default=os.environ.get("TCL_BIN", "target/debug/tcl"))
    ap.add_argument("--releases", default=",".join(RELEASES))
    ap.add_argument("--profile", default="full")
    ap.add_argument("--show", action="store_true", help="print rewrites and report")
    ap.add_argument("--json", action="store_true")
    a = ap.parse_args()
    wrapper = tempfile.NamedTemporaryFile("w", suffix=".tcl", delete=False)
    wrapper.write(WRAPPER)
    wrapper.close()
    bad = 0
    rows = []
    for f in a.files:
        src = Path(f).read_text()
        for rel in a.releases.split(","):
            tclsh = os.path.expanduser(f"~/.local/bin/tclsh{rel}")
            rewritten, report = opt(a.tcl, f, rel, a.profile)
            o = behaviour(tclsh, src, wrapper.name)
            r = behaviour(tclsh, rewritten, wrapper.name)
            same = o == r
            bad += not same
            rows.append({"file": f, "release": rel, "same": same, "orig": o, "opt": r,
                         "changed": rewritten.strip() != src.strip(), "report": report})
            if not a.json:
                flag = "SAME" if same else "DIFF"
                print(f"{flag} {f} tcl{rel} changed={rewritten.strip() != src.strip()} "
                      f"orig(exit={o['exit']} out={o['stdout']!r} err={o['stderr'][:80]!r} src={o['sourced'].strip()!r}) "
                      f"opt(exit={r['exit']} out={r['stdout']!r} err={r['stderr'][:80]!r} src={r['sourced'].strip()!r})")
                if a.show:
                    print("  rewrite:", rewritten.strip().replace("\n", "\n           "))
                    for line in report:
                        print("  ", line)
    os.unlink(wrapper.name)
    if a.json:
        print(json.dumps(rows, indent=1))
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
