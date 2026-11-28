#!/usr/bin/env python3
"""Apply `consider importing` suggestions from cargo JSON (argv[1]) to files
under the P05 tree. Picks std first, then a single candidate, then the
public tcl_compiler re-export with the shortest path."""
import collections
import json
import re
import sys

ROOT = "/home/user/tcl-lsp/"
PREFIX = ("rust/tcl-compiler-it/tests/it_2/unit_p05/",)
ins = collections.defaultdict(dict)  # file -> {(pos, name): text}
private_fix = collections.defaultdict(set)


def pick(cands):
    cands = sorted(set(cands), key=lambda c: (not c.startswith("use std::"), not c.startswith("use tcl_compiler::"), len(c)))
    if not cands:
        return None
    return cands[0]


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
    for ch in m["children"]:
        if not ch["message"].startswith("consider importing"):
            continue
        by = collections.defaultdict(list)
        for sp in ch["spans"]:
            r = sp.get("suggested_replacement")
            if r and r.startswith("use ") and sp["file_name"].startswith(PREFIX):
                by[(sp["file_name"], sp["byte_start"])].append(r)
        for (f, pos), cs in by.items():
            c = pick(cs)
            name = re.search(r"(\w+);\s*$", c).group(1)
            ins[f].setdefault((pos, name), c)

for f, d in ins.items():
    data = open(ROOT + f, "rb").read()
    bypos = collections.defaultdict(list)
    for (pos, name), c in d.items():
        bypos[pos].append(c)
    for pos in sorted(bypos, reverse=True):
        # how is the insertion point indented?
        ls = data.rfind(b"\n", 0, pos) + 1
        ind = data[ls:pos].decode()
        txt = "".join(sorted(set(bypos[pos])))
        if ind.strip() == "":
            txt = txt.replace("\n", "\n" + ind)
            txt = txt[: -len(ind)] if ind else txt
        data = data[:pos] + txt.encode() + data[pos:]
    open(ROOT + f, "wb").write(data)
    print(f, sum(len(v) for v in bypos.values()))
