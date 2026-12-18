#!/usr/bin/env python3
"""fx_0922+: namespace spelling aliases: store spelled X, read spelled Y, in a proc (relative vs absolute vs colon-run)."""
import os, sys
OUT = sys.argv[1]
HDR = "namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}\n"
sp = ["a::b", "a:::b", "a::::b", "::a::b", "::a:::b", "::::a::b"]
start = int(sys.argv[2]) if len(sys.argv) > 2 else 922
ex = []
for X in sp:
    for Y in sp:
        ex.append(("A-store-quotedread", f'proc PN {{}} {{set {X} 3; if 1 "puts \\${Y}"}}\nif {{[catch {{PN}} r]}} {{puts "ERR: $r"}} else {{puts "OK: $r"}}\n'))
        ex.append(("A-store-directread", f'proc PN {{}} {{set {X} 3; puts ${Y}}}\nif {{[catch {{PN}} r]}} {{puts "ERR: $r"}} else {{puts "OK: $r"}}\n'))
        ex.append(("A-store-outerread", f'proc PN {{}} {{set {X} 3; return}}\nPN\nif {{[catch {{set v ${Y}}} r]}} {{puts "ERR: $r"}} else {{puts "OK: $r"}}\n'))
idx = open(os.path.join(OUT, "INDEX.txt"), "a")
for k, (tag, t) in enumerate(ex):
    i = start + k
    t = t.replace("PN", "p_%d" % i) + f"puts @@FXEND_{i}@@\n"
    open(os.path.join(OUT, "fx_%04d.tcl" % i), "w").write(f"# fixture {i}: {tag} {sp[(k//3)//6]}->{sp[(k//3)%6]}\n" + t)
    idx.write("fx_%04d %s\n" % (i, tag))
print(len(ex))
