#!/usr/bin/env python3
"""time_big.py : per-file CPU time (user+sys, via rusage, immune to the shared host's load) for the N largest corpus files on fixed/base, plus a tiny file for the ~3.5 s process-startup baseline."""
import json, os, resource, subprocess, sys, time
from pathlib import Path
root = Path(__file__).resolve().parent.parent
files = sorted((l.strip() for l in open(root / 'results/corpus-files-small.txt') if l.strip()), key=lambda f: -os.path.getsize(f))[:int(sys.argv[1])]
BINS = {'fixed': '/home/user/rc2/target/debug/tcl', 'base': '/home/user/rc/target/debug/tcl'}
tiny = '/tmp/claude-0/s/252694261972/scratchpad/hi.tcl'
def t(b, f):
    r0 = resource.getrusage(resource.RUSAGE_CHILDREN); w = time.time()
    p = subprocess.run([BINS[b], 'diag', '--dialect', 'tcl8.6', '--json', f], capture_output=True, timeout=1200)
    r1 = resource.getrusage(resource.RUSAGE_CHILDREN)
    return round(r1.ru_utime - r0.ru_utime + r1.ru_stime - r0.ru_stime, 2), round(time.time() - w, 1), p.returncode
rows = []
for b in BINS:
    rows.append((b, tiny, 0) + t(b, tiny))
    for f in files: rows.append((b, f, os.path.getsize(f)) + t(b, f)); print(rows[-1], flush=True)
(root / 'results/corpus-timing.json').write_text(json.dumps(rows, indent=1))
