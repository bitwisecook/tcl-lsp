#!/usr/bin/env python3
"""Index of tcl_compiler's publicly nameable items: name -> [public paths].
Walks `pub mod` from lib.rs; in each public module collects `pub` items and
`pub use` re-exports (leaf names). Writes pubindex.json."""
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(__file__))
from util import flatten_use  # noqa: E402

SRC = "/home/user/tcl-lsp/rust/tcl-compiler/src/"
HERE = os.path.dirname(os.path.abspath(__file__))


def modfile(segs):
    if not segs:
        return SRC + "lib.rs"
    base = SRC + "/".join(segs)
    for c in (base + ".rs", base + "/mod.rs"):
        if os.path.exists(c):
            return c
    return None


def strip_tests(text):
    return text


index = {}


def add(name, path):
    index.setdefault(name, [])
    if path not in index[name]:
        index[name].append(path)


def walk(segs, seen):
    f = modfile(segs)
    if not f or f in seen:
        return
    seen.add(f)
    text = open(f).read()
    mp = "::".join(["tcl_compiler"] + segs)
    # path attrs ignored
    for m in re.finditer(r"^pub mod (\w+)\s*[;{]", text, re.M):
        add(m.group(1), mp + "::" + m.group(1))
        walk(segs + [m.group(1)], seen)
    for m in re.finditer(r"^pub (?:const |unsafe )*(?:struct|enum|fn|trait|type|const|static|union) (\w+)", text, re.M):
        add(m.group(1), mp + "::" + m.group(1))
    for m in re.finditer(r"^pub use ([^;]+);", text, re.M):
        for p in flatten_use(m.group(1)):
            if p.endswith("*"):
                continue
            name = p.split(" as ")[1] if " as " in p else p.split("::")[-1]
            add(name.strip(), mp + "::" + name.strip())
    for m in re.finditer(r"^\s*macro_rules!\s*(\w+)", text, re.M):
        pass


walk([], set())
json.dump(index, open(HERE + "/pubindex.json", "w"), indent=0)
print(len(index))
