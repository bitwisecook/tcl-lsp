#!/usr/bin/env python3
"""Scaling fixtures for timing (run individually, not in the batch)."""
import os
os.makedirs("timing", exist_ok=True)
for n in (200, 400, 800, 1600):
    s = "set ys {}\nset i 3\n" + "".join(f"if {{$i == {k}}} {{lappend ys {k}}}\n" for k in range(n)) + "puts [llength $ys]\n"
    open(f"timing/chain-noloop-{n}.tcl", "w").write(s)
for n in (300, 600, 1000):
    s = "set ys {}\nforeach i {1 2 3} {\n" + "".join(f"    if {{$i == {k}}} {{lappend ys {k}}}\n" for k in range(n)) + "}\nputs [llength $ys]\n"
    open(f"timing/chain-loop-{n}.tcl", "w").write(s)
for n in (200, 400, 800):  # no accumulator at all: is the cost the analyser's, not the shimmer pass's?
    s = "set i 3\n" + "".join(f"if {{$i == {k}}} {{puts {k}}}\n" for k in range(n))
    open(f"timing/chain-noloop-noacc-{n}.tcl", "w").write(s)
