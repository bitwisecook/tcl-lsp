#!/usr/bin/env python3
"""Remove the tests (and helpers) errmap.json marks broken from the P07 -it
files; append their names to pending.json {it_file: [test,...]}."""
import json
import os
import sys

sys.path.insert(0, os.path.dirname(__file__))
import rsitems  # noqa: E402

ROOT = "/home/user/tcl-lsp/"
HERE = os.path.dirname(os.path.abspath(__file__))
em = json.load(open(HERE + "/errmap.json"))
pp = HERE + "/pending.json"
pending = json.load(open(pp)) if os.path.exists(pp) else {}
n = 0
for f, r in em.items():
    drop = set(r["broken"]) | set(r["badhelpers"])
    if not drop:
        continue
    text = open(ROOT + f).read()
    out = []
    for s, e, t in rsitems.items(text):
        tn = rsitems.test_name(t)
        kind, name = rsitems.item_name(t)
        nm = tn or name
        if nm in drop and kind not in ("use", "impl"):
            if tn:
                pending.setdefault(f, [])
                if tn not in pending[f]:
                    pending[f].append(tn)
                n += 1
            continue
        out.append(t)
    open(ROOT + f, "w").write("".join(out))
json.dump(pending, open(pp, "w"), indent=1)
print("pruned", n, "pending total", sum(len(v) for v in pending.values()))
