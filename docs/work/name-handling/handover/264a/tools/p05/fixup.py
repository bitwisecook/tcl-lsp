#!/usr/bin/env python3
"""One fix round over cargo JSON (argv[1]) for the P05 tree:
- E0603 private-path errors with a suggested public re-export: apply it;
- `consider importing` suggestions: add the import (std first);
- unresolved/private/duplicate errors on a flattened `use` line: drop the line.
Prints what is left."""
import collections
import json
import re
import sys
import os

ROOT = "/home/user/tcl-lsp/"
PREFIX = "rust/tcl-compiler-it/tests/p05_draft/unit_p05/"
edits = collections.defaultdict(dict)  # file -> {(start,end): repl}
dropline = collections.defaultdict(set)  # file -> line numbers (1-based)
inserts = collections.defaultdict(lambda: collections.defaultdict(set))
left = []
PUB = json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "pubindex.json")))
topins = collections.defaultdict(set)


def pick(cands):
    cands = sorted(set(cands), key=lambda c: (not c.startswith("use std::"), not c.startswith("use tcl_compiler::"), "unit_p05" in c, "::_" in c, len(c)))
    return cands[0] if cands else None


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
    if not prim or not os.path.normpath(prim[0]["file_name"]).startswith(PREFIX):
        left.append(m)
        continue
    p = prim[0]
    f = os.path.normpath(p["file_name"])
    code = (m["code"] or {}).get("code")
    fixed = False
    for ch in m["children"]:
        if ch["message"].startswith("consider importing"):
            by = collections.defaultdict(list)
            for sp in ch["spans"]:
                r = sp.get("suggested_replacement")
                if r and r.startswith("use ") and os.path.normpath(sp["file_name"]) == f:
                    by[sp["byte_start"]].append(r)
            for pos, cs in by.items():
                inserts[f][pos].add(pick(cs))
                fixed = True
                break
        elif code == "E0603" and ch["spans"] and ch["spans"][0].get("suggested_replacement") is not None:
            sp = ch["spans"][0]
            if os.path.normpath(sp["file_name"]) == f:
                edits[f][(sp["byte_start"], sp["byte_end"])] = sp["suggested_replacement"]
                fixed = True
        if fixed:
            break
    if not fixed:
        text = p.get("text") or []
        ltxt = text[0]["text"] if text else ""
        if ltxt.lstrip().startswith("use ") and code in ("E0603", "E0432", "E0252", "E0433", "E0659", "E0254"):
            dropline[f].add(p["line_start"])
            fixed = True
    if not fixed:
        mm = re.match(r"cannot find (?:type|function|value|struct, variant or union type|trait|macro) `(\w+)` in this scope", m["message"])
        if mm and mm.group(1) in PUB:
            cands = PUB[mm.group(1)]
            c = sorted(cands, key=lambda c: (c.count("::"), c))[0]
            topins[f].add("use %s;\n" % c)
            fixed = True
    if not fixed:
        left.append(m)

files = set(edits) | set(dropline) | set(inserts) | set(topins)
for f in files:
    data = open(ROOT + f, "rb").read()
    ops = []
    if topins[f]:
        mt = None
        for mt in re.finditer(rb"^use [^\n]*\n", data, re.M):
            pass
        if mt:
            pos = mt.end()
        else:
            md = None
            for md in re.finditer(rb"^(//[^\n]*)?\n", data[:4000], re.M):
                if not md.group(0).startswith(b"//") and md.start() > 0:
                    pass
            m2 = re.search(rb"^(#\[|fn |mod |const |struct |enum |static |impl |type |pub )", data, re.M)
            pos = m2.start() if m2 else len(data)
        ops.append((pos, pos, "".join(sorted(topins[f])).encode()))
    for (s, e), r in edits[f].items():
        ops.append((s, e, r.encode()))
    for pos, cs in inserts[f].items():
        ls = data.rfind(b"\n", 0, pos) + 1
        ind = data[ls:pos].decode()
        txt = "".join(sorted(cs))
        if ind and ind.strip() == "":
            txt = txt.replace("\n", "\n" + ind)[: -len(ind)]
        ops.append((pos, pos, txt.encode()))
    starts = [0]
    for i, b in enumerate(data):
        if b == 10:
            starts.append(i + 1)
    for ln in dropline[f]:
        s = starts[ln - 1]
        e = starts[ln] if ln < len(starts) else len(data)
        ops.append((s, e, b""))
    ops.sort(key=lambda o: (o[0], o[1]), reverse=True)
    last = None
    for s, e, r in ops:
        if last is not None and e > last:
            continue
        data = data[:s] + r + data[e:]
        last = s
    open(ROOT + f, "wb").write(data)
print("files touched", len(files), "edits", sum(len(v) for v in edits.values()), "drops", sum(len(v) for v in dropline.values()), "inserts", sum(len(v) for v in inserts.values()))
print("left", len(left))
c = collections.Counter(m["message"][:100] for m in left)
for k, v in c.most_common(40):
    print(v, k)
