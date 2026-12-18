#!/usr/bin/env python3
"""Generate arity fixtures for every `("name", Arity::..)` row in the BASE misc_ext.rs. Usage: gen_nearby.py OUTDIR"""
import re, sys, subprocess, os
out = sys.argv[1]; os.makedirs(out, exist_ok=True)
src = subprocess.run(["git", "-C", "/home/user/tcl-lsp", "show", "3c98db1e3a^1:rust/tcl-registry/src/commands/tcllib/misc_ext.rs"], capture_output=True, text=True).stdout
tbl = dict((c, p) for p, c in re.findall(r'\(\s*"([^"]+)",\s*([A-Z_0-9]+_CMDS)\s*\)', src))
pkg_of = {}
for blk in re.split(r'\n(?=(?:pub )?const )', src):
    m = re.match(r'(?:pub )?const ([A-Z_0-9]+_CMDS): &\[Row\]', blk)
    if not m: continue
    for nm in re.findall(r'\(\s*"([^"]+)",\s*Arity::', blk):
        pkg_of[nm] = tbl.get(m.group(1))
rows = re.findall(r'\(\s*"([^"]+)",\s*Arity::(exact|at_least|new|any)\(([0-9, ]*)\)', src)
rows += [(m, "any", "") for m in re.findall(r'\(\s*"([^"]+)",\s*Arity::any', src)]
seen = set(); n = 0
for name, kind, a in rows:
    if name in seen: continue
    seen.add(name)
    args = [int(x) for x in a.split(",") if x.strip()]
    if kind == "exact": lo = hi = args[0]
    elif kind == "at_least": lo, hi = args[0], None
    elif kind == "new": lo, hi = args
    else: lo, hi = 0, None
    cases = {}
    if lo > 0: cases["short"] = lo - 1
    cases["min"] = lo
    cases["over"] = (hi + 1) if hi is not None else lo + 3
    fn = name.replace("::", "_")
    for k, c in cases.items():
        with open(f"{out}/n-{fn}-{k}.tcl", "w") as f:
            f.write((f"package require {pkg_of[name]}\n" if pkg_of.get(name) else "") + name + "".join(f" a{i}" for i in range(c)) + "\n")
            n += 1
print(len(seen), "rows,", n, "fixtures")
