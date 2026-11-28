#!/usr/bin/env python3
"""Map cargo JSON errors (argv[1]) to the enclosing top-level item of each P07
file. Writes errmap.json: {file: {item: [messages]}} and prints a summary:
per file, broken tests (directly or through a broken helper) / total."""
import collections
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(__file__))
import rsitems  # noqa: E402

ROOT = "/home/user/tcl-lsp/"
PREFIX = "rust/tcl-compiler-it/tests/p07_draft/unit_p07/"
HERE = os.path.dirname(os.path.abspath(__file__))
errs = collections.defaultdict(list)
for line in open(sys.argv[1]):
    try:
        m = json.loads(line)
    except Exception:
        continue
    if m.get("reason") != "compiler-message":
        continue
    m = m["message"]
    if m["level"] != "error":
        continue
    prim = [s for s in m["spans"] if s["is_primary"]]
    if not prim:
        continue
    f = os.path.normpath(prim[0]["file_name"])
    if f.startswith(PREFIX):
        errs[f].append((prim[0]["byte_start"], m["message"]))


def file_items(path):
    text = open(ROOT + path).read()
    out = []
    for s, e, t in rsitems.items(text):
        kind, name = rsitems.item_name(t)
        tn = rsitems.test_name(t)
        out.append((s, e, tn or name, bool(tn), t))
    return out


result = {}
summary = []
allfiles = []
for dp, _, fs in os.walk(ROOT + PREFIX):
    for fn in fs:
        if fn.endswith(".rs") and fn != "mod.rs":
            allfiles.append(os.path.relpath(os.path.join(dp, fn), ROOT))
for f in sorted(allfiles):
    its = file_items(f)
    bad = collections.defaultdict(list)
    for pos, msg in errs.get(f, []):
        for s, e, name, ist, t in its:
            if s <= pos < e:
                bad[name].append(msg)
                break
    # helpers broken -> tests that mention them
    badhelpers = {n for n in bad if not any(n == x[2] and x[3] for x in its)}
    changed = True
    while changed:
        changed = False
        for s, e, name, ist, t in its:
            if ist or name in badhelpers or not name:
                continue
            if any(re.search(r"\b%s\b" % re.escape(h), t) for h in badhelpers if h):
                badhelpers.add(name)
                changed = True
    tests = [(name, t) for s, e, name, ist, t in its if ist]
    broken = {}
    for name, t in tests:
        why = list(bad.get(name, []))
        hs = [h for h in badhelpers if h and re.search(r"\b%s\b" % re.escape(h), t)]
        if why or hs:
            broken[name] = {"errs": why, "helpers": hs}
    result[f] = {"tests": [n for n, _ in tests], "broken": broken, "badhelpers": {h: bad.get(h, []) for h in badhelpers}}
    summary.append((f, len(broken), len(tests), sorted(badhelpers)))
json.dump(result, open(HERE + "/errmap.json", "w"), indent=1)
tb = sum(s[1] for s in summary)
tt = sum(s[2] for s in summary)
print("broken", tb, "of", tt)
for f, b, t, h in summary:
    print(f"{b:3}/{t:3} {f[len(PREFIX):]} helpers={h[:6]}")
