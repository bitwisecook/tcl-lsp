#!/usr/bin/env python3
"""run_native.py FXDIR OUT.json -> tclsh verdict per fixture x dialect (absent-read variable names)."""
import json, subprocess, sys, glob, os, re, tempfile, shutil
from concurrent.futures import ThreadPoolExecutor
fxdir, out = sys.argv[1:3]
home = os.path.expanduser("~/.local/bin")
shells = {"tcl8.4":"tclsh8.4","tcl8.5":"tclsh8.5","tcl8.6":"tclsh8.6","tcl9.0":"tclsh9.0","tcl9.1":"tclsh9.1"}
files = sorted(glob.glob(os.path.join(fxdir, "*.tcl")))
pat = re.compile(r"""can't read "([^"(]+)(?:\([^"]*\))?": (no such variable|no such element in array|variable is array|variable isn't array)""")
def one(args):
    d, f = args
    wd = tempfile.mkdtemp(prefix="nat")
    try:
        p = subprocess.run([os.path.join(home, shells[d]), f], capture_output=True, text=True, timeout=30, cwd=wd, stdin=subprocess.DEVNULL)
        so, se = p.stdout, p.stderr
        se = "\n".join(l for l in se.splitlines() if "pkgIndex" not in l)
        absent = sorted({m[1] for m in pat.finditer(so + "\n" + se)})
        kinds = sorted({m[2] for m in pat.finditer(so + "\n" + se)})
        other_err = bool(p.returncode) and not absent
        return (os.path.basename(f)[:-4], d, dict(rc=p.returncode, absent=absent, kinds=kinds, other_err=other_err,
                tail=(se.strip()[-200:] if p.returncode else ""), out=so[-300:]))
    except subprocess.TimeoutExpired:
        return (os.path.basename(f)[:-4], d, dict(rc=-9, absent=[], kinds=[], other_err=True, tail="timeout", out=""))
    finally:
        shutil.rmtree(wd, ignore_errors=True)
res = {}
with ThreadPoolExecutor(2) as ex:
    for name, d, r in ex.map(one, [(d, f) for f in files for d in shells]):
        res.setdefault(name, {})[d] = r
json.dump(res, open(out, "w"))
print(len(res), "fixtures native")
