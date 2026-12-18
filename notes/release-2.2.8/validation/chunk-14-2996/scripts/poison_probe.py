#!/usr/bin/env python3
"""Which fixtures make `minify --compact` skip compaction for the whole input set? Pair each with a known-compactable probe."""
import subprocess, sys, os
from concurrent.futures import ThreadPoolExecutor
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
env = dict(os.environ, LC_ALL="C.UTF-8")
T = "/home/user/rc4/target/debug/tcl"
probe = ROOT + "/fixtures/fx_0690.tcl"
ids = [int(x) for x in sys.argv[2].split(",")]
d = sys.argv[1]
def run(i):
    f = f"{ROOT}/fixtures/fx_{i:04d}.tcl"
    out = subprocess.run([T, "minify", "--compact", "--dialect", "tcl" + d, probe, f], capture_output=True, env=env).stdout.decode()
    return i, "set a 5" in out
with ThreadPoolExecutor(10) as ex:
    for i, ok in ex.map(run, ids):
        print(i, "ok" if ok else "POISON")
