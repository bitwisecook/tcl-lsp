#!/usr/bin/env python3
"""Paired, alternating CLI benchmark pinned to one CPU.

usage: cli_bench.py CPU OUT.json SPEC... where SPEC is reps:dialect:file
Binaries come from BINS (comma-separated dirs). Records user+sys CPU, wall,
exit status and a hash of stdout for each run.
"""
import hashlib
import json
import os
import statistics
import subprocess
import sys
import time

cpu, out = sys.argv[1], sys.argv[2]
specs = [s.split(":", 2) for s in sys.argv[3:]]
bins = os.environ["BINS"].split(",")
rows = []
for reps, dialect, path in specs:
    for i in range(int(reps)):
        order = bins if i % 2 == 0 else bins[::-1]
        for b in order:
            t = time.monotonic()
            p = subprocess.Popen(
                ["taskset", "-c", cpu, f"{b}/tcl", "diag", "--dialect", dialect, path],
                stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
            )
            data = p.stdout.read()
            _, status, ru = os.wait4(p.pid, 0)
            row = {
                "file": path, "dialect": dialect, "bin": os.path.basename(b), "rep": i,
                "cpu": ru.ru_utime + ru.ru_stime, "wall": time.monotonic() - t,
                "status": os.waitstatus_to_exitcode(status),
                "out_sha": hashlib.sha256(data).hexdigest()[:16],
                "load1": os.getloadavg()[0],
            }
            rows.append(row)
            print(json.dumps(row), flush=True)
json.dump(rows, open(out, "w"), indent=1)
print("\nfile | binary | n | CPU median [min..max] s | stdout hashes")
for reps, dialect, path in specs:
    for b in bins:
        r = [x for x in rows if x["file"] == path and x["bin"] == os.path.basename(b)]
        c = [x["cpu"] for x in r]
        print(f"{os.path.basename(path)} ({dialect}) | {os.path.basename(b)} | {len(c)} | "
              f"{statistics.median(c):.2f} [{min(c):.2f}..{max(c):.2f}] | {sorted({x['out_sha'] for x in r})}")
