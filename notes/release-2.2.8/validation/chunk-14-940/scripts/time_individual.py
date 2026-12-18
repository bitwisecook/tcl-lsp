#!/usr/bin/env python3
"""time_individual.py OUT.txt files... : per-file wall and child-CPU time, base and fixed, tcl8.6 (timeout 200s)."""
import subprocess, sys, time, resource, os
B = "/tmp/claude-0/s/252694261972/scratchpad/v940/bin"
out = open(sys.argv[1], "w")
for f in sys.argv[2:]:
    for b in ("base", "fixed"):
        r0 = resource.getrusage(resource.RUSAGE_CHILDREN); t = time.time()
        try:
            p = subprocess.run([f"{B}/tcl-{b}", "diag", "--dialect", "tcl8.6", "--json", "--fail-on", "none", f], capture_output=True, timeout=200); rc = p.returncode
        except subprocess.TimeoutExpired: rc = "TIMEOUT"
        r1 = resource.getrusage(resource.RUSAGE_CHILDREN)
        out.write(f"{os.path.basename(f)} {b} rc={rc} wall={time.time()-t:.1f}s cpu={(r1.ru_utime-r0.ru_utime):.1f}s\n"); out.flush()
