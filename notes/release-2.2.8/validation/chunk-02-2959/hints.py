#!/usr/bin/env python3
"""Collateral check: non-W210 diagnostics that differ between fixed and base on the fx/ fixtures (tcl8.6, CLI).
Writes hints.json."""
import json, os, re, subprocess, shutil
from concurrent.futures import ThreadPoolExecutor
HERE = os.path.dirname(os.path.abspath(__file__))
SP = "/tmp/claude-0/s/252694261972/scratchpad"
CLI = {"fixed": "/home/user/rc/target/debug/tcl", "base": SP + "/base-3066p1/target/debug/tcl"}
man = json.load(open(HERE + "/fx/manifest.json"))
def one(args):
    n, w = args
    d = f"{SP}/v3066/iso/{n}"
    r = subprocess.run([CLI[w], "diag", "--json", "--dialect", "tcl8.6", f"{d}/{n}.test"], capture_output=True, text=True, cwd=d)
    j = json.loads(r.stdout[r.stdout.index("["):])[0]["diagnostics"]
    return (n, w), sorted((x["code"], x["line"], x["column"]) for x in j if x["code"] != "W210")
with ThreadPoolExecutor(6) as ex:
    res = dict(ex.map(one, [(m["name"], w) for m in man for w in CLI]))
diff = {}
for m in man:
    f, b = res[(m["name"], "fixed")], res[(m["name"], "base")]
    if f != b:
        diff[m["name"]] = dict(fixed=f, base=b)
json.dump(diff, open(HERE + "/hints.json", "w"), indent=1)
import collections
c = collections.Counter()
for n, d in diff.items():
    for code in {x[0] for x in d["fixed"]} ^ {x[0] for x in d["base"]}:
        c[(code, "new" if code in {x[0] for x in d["fixed"]} else "gone")] += 1
print(len(diff), "fixtures differ;", dict(c))
