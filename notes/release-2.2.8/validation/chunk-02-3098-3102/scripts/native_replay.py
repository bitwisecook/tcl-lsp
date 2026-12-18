#!/usr/bin/env python3
"""Re-run the recorded native outcomes with the pinned local shells and compare to the receipts.
usage: native_replay.py REPLAY_ROOT OUT.json  (receipt paths fixed below)"""
import json, subprocess, sys, os, re
from pathlib import Path
R = Path(sys.argv[1]); out = sys.argv[2]
A = Path("/home/user/audit/notes")
pins = {"8.4.20":"tclsh8.4","8.5.19":"tclsh8.5","8.6.18":"tclsh8.6","9.0.5":"tclsh9.0","9.1.0":"tclsh9.1"}
home = os.path.expanduser("~/.local/bin")
def run(pin, f):
    exe = os.path.join(home, pins[pin])
    p = subprocess.run([exe, str(f)], capture_output=True, text=True, timeout=60, cwd=str(Path(f).parent))
    return p.returncode, p.stdout
def norm(s):  # drop volatile lines (time, temp dirs, pkg index noise)
    s = re.sub(r"/tmp/\S+|/var/\S+", "<path>", s)
    s = re.sub(r"\d+\.\d+ ?(ms|s)\b", "<t>", s)
    return s
res = {}
def cmp(label, rows, resolve):
    ok = bad = 0; diffs = []
    for r in rows:
        f = resolve(r)
        if f is None or not f.exists(): diffs.append((r["release"], r["fixture"], "missing fixture")); bad += 1; continue
        rc, so = run(r["release"], f)
        rec_rc = r.get("exit", r.get("status"))
        if rc == rec_rc and norm(so) == norm(r["stdout"]): ok += 1
        else:
            bad += 1; diffs.append((r["release"], r["fixture"], f"rc {rc} vs {rec_rc}", norm(so)[:200], norm(r["stdout"])[:200]))
    res[label] = dict(total=ok+bad, match=ok, mismatch=bad, diffs=diffs)
    print(label, ok, "/", ok+bad)
d3098 = json.load(open(A/"3098/chunk02-restart/merged-899dcbed/native.json"))
rows = d3098 if isinstance(d3098, list) else sum(d3098.values(), [])
cmp("3098-all70", rows, lambda r: (R/"c279"/r["fixture"]) if (R/"c279"/r["fixture"]).exists() else (R/"2914"/r["fixture"]))
d = json.load(open(A/"3102/chunk02-restart/merged-504254ba/native.json"))
cmp("3102-recorded100", d["tcl02-recorded"], lambda r: R/"recorded"/r["fixture"])
cmp("3102-tcltest135", d["tcl02-tcltest-fx"], lambda r: R/"tcltest"/r["fixture"])
cmp("3102-array10", d["tcl02-array-review"], lambda r: R/"array"/r["fixture"])
cmp("3102-scalar60", d["tcl02-scalar-review"], lambda r: R/"scalar"/r["fixture"])
json.dump(res, open(out, "w"), indent=1)
