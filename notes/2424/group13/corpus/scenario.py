"""scenario.py C — corpus files defining `proc ns::name` for a namespace the file never names in `namespace eval`."""
import re, sys
from pathlib import Path
files = Path(sys.argv[1], "files.txt").read_text().split()
proc_re = re.compile(r'^\s*proc\s+(?:::)?([A-Za-z0-9_]+(?:::[A-Za-z0-9_]+)*)::[A-Za-z0-9_]+\s', re.M)
hits = []; nprocs = 0
for f in files:
    s = Path(f).read_text(errors="replace")
    missing = [ns for ns in set(proc_re.findall(s)) if ns.split("::")[0] != "tcl"
               and not re.search(r'namespace\s+eval\s+(?:::)?' + re.escape(ns) + r'\b', s)]
    if missing:
        hits.append((f, missing))
        nprocs += sum(len(re.findall(r'^\s*proc\s+(?:::)?' + re.escape(m) + r'::', s, re.M)) for m in missing)
print(f"files defining a qualified proc in a namespace the file never names in `namespace eval`: {len(hits)} ({nprocs} procs)")
for f, m in hits:
    print(" ", f.replace("/home/user/tcl-lsp/tmp/", ""), " ".join(sorted(m)))
