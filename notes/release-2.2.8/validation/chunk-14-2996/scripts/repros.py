#!/usr/bin/env python3
import json, os, sys
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
S = json.load(open(ROOT + "/results/scores.json"))
def body(path):
    return "\n".join(l for l in open(path, encoding="utf-8").read().split("\n")
                     if l and not l.startswith("namespace eval a::b::c") and "FXEND" not in l and not l.startswith("# fixture"))
def show(i, d):
    k = lambda b: S[f"{i}|{b}|opt|{d}"]
    s = [f"#### fx_{i:04d}  (tcl{d})  ocodes base={k('base')['codes']} fixed={k('fixed')['codes']}",
         "source:", "```tcl", body(f"{ROOT}/fixtures/fx_{i:04d}.tcl"), "```"]
    for b in ("base", "fixed"):
        s += [f"`tcl opt` ({b}):", "```tcl", body(f"{ROOT}/results/out/{b}/opt/{d}/fx_{i:04d}.tcl"), "```"]
    o = k("fixed")["orig"]["out"].replace("@@FXEND_%d@@\n" % i, "").rstrip("\n")
    s.append("tclsh (original): `" + o.replace("\n", " ⏎ ") + "`")
    for b in ("base", "fixed"):
        g = k(b)["got"]["out"].replace("@@FXEND_%d@@\n" % i, "").rstrip("\n")
        s.append(f"tclsh (after {b} opt): `" + g.replace("\n", " ⏎ ") + f"`  -> {k(b)['status']}")
    return "\n".join(s) + "\n"
for a in sys.argv[1:]:
    i, d = a.split(":"); print(show(int(i), d))
