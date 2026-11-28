#!/usr/bin/env python3
"""Apply machine-applicable rustc suggestions from `cargo check --message-format=json`
(stdin) to the files named as arguments (repo-relative, or prefixes ending in /)."""
import json
import sys
from collections import defaultdict

ROOT = "/home/user/tcl-lsp/"
allowed = sys.argv[1:]


def ok(path):
    return any(path == a or (a.endswith("/") and path.startswith(a)) for a in allowed)


edits = defaultdict(set)
errors = []
for line in sys.stdin:
    try:
        msg = json.loads(line)
    except Exception:
        continue
    if msg.get("reason") != "compiler-message":
        continue
    m = msg["message"]
    if m["level"] == "error":
        errors.append(m["rendered"])

    def walk(d):
        for sp in d.get("spans", []):
            if sp.get("suggestion_applicability") == "MachineApplicable" and sp.get("suggested_replacement") is not None:
                if ok(sp["file_name"]):
                    edits[sp["file_name"]].add((sp["byte_start"], sp["byte_end"], sp["suggested_replacement"]))
        for c in d.get("children", []):
            walk(c)

    if m.get("code") and m["code"]["code"] in ("unused_imports", "unused_mut", "unused_parens", "unused_braces"):
        walk(m)

for f, es in edits.items():
    data = open(ROOT + f, "rb").read()
    es = sorted(es, key=lambda e: (e[0], e[1]), reverse=True)
    last = None
    for s, e, r in es:
        if last is not None and e > last:
            continue  # overlapping
        data = data[:s] + r.encode() + data[e:]
        last = s
    open(ROOT + f, "wb").write(data)
    print(f"fixed {len(es)} in {f}")
for e in errors:
    print(e)
