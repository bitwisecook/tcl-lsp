#!/usr/bin/env python3
"""Poor man's profiler: sample a command's stacks with gdb and aggregate frames."""
import collections
import re
import subprocess
import sys
import time

interval = float(sys.argv[1])
out = sys.argv[2]
cmd = sys.argv[3:]
proc = subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
samples = []
time.sleep(interval)
while proc.poll() is None:
    r = subprocess.run(
        ["gdb", "-p", str(proc.pid), "-batch", "-nx", "-ex", "set pagination off",
         "-ex", "thread apply all bt 200"],
        capture_output=True, text=True,
    )
    threads = re.split(r"\nThread ", r.stdout)
    for t in threads:
        frames = re.findall(r"^#\d+\s+(?:0x[0-9a-f]+ in )?(\S+?)(?: \(|$)", t, re.M)
        frames = [re.sub(r"::h[0-9a-f]{16}$", "", f) for f in frames]
        if any(f.startswith("tcl_compiler") or f.startswith("tcl_lsp") for f in frames):
            samples.append(frames)
    time.sleep(interval)
incl = collections.Counter()
self_ = collections.Counter()
for s in samples:
    if s:
        self_[s[0]] += 1
    for f in set(s):
        incl[f] += 1
with open(out, "w") as fh:
    fh.write(f"samples {len(samples)}\n== inclusive ==\n")
    for f, c in incl.most_common(120):
        fh.write(f"{c:5d} {100*c/max(1,len(samples)):5.1f}% {f}\n")
    fh.write("== self ==\n")
    for f, c in self_.most_common(40):
        fh.write(f"{c:5d} {f}\n")
    fh.write("== stacks ==\n")
    for s in samples:
        fh.write(" <- ".join(x for x in s if "tcl_" in x)[:4000] + "\n")
print(f"{len(samples)} samples -> {out}")
