#!/usr/bin/env python3
"""Run every fixture under every tclsh; write results/truth.json: {fixture: {profile: {site: {rc,val,origin,all:[...]}}}}"""
import json, re, subprocess, sys
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
HERE = Path(__file__).resolve().parent
PIN = Path.home()/".local/bin"
P = {"tcl8.4":"tclsh8.4","tcl8.5":"tclsh8.5","tcl8.6":"tclsh8.6","tcl9.0":"tclsh9.0","tcl9.1":"tclsh9.1"}
man = json.load(open(HERE/"fx/manifest.json"))
def one(a):
    fx, prof = a
    p = subprocess.run([str(PIN/P[prof]), str(HERE/"truth_runner.tcl"), str(HERE/"fx"/(fx["name"]+".tcl"))], capture_output=True, text=True, timeout=60)
    sites = {}
    errs = []
    for l in p.stdout.splitlines():
        m = re.match(r"^([ST]\d+)=(\d)\|(.*?)\|(\d)\|(.*)$", l)
        if m:
            sites.setdefault(m.group(1), []).append({"rc": int(m.group(2)), "val": m.group(3), "orc": int(m.group(4)), "origin": m.group(5)})
        elif l.startswith("@@err"): errs.append(l[6:])
    return fx["name"], prof, {"sites": sites, "errs": errs, "rc": p.returncode, "stderr": p.stderr[:200]}
out = {}
with ThreadPoolExecutor(8) as ex:
    for n, prof, r in ex.map(one, [(f, p) for f in man for p in P]):
        out.setdefault(n, {})[prof] = r
json.dump(out, open(HERE/"results/truth.json", "w"), indent=0)
print(len(out))
