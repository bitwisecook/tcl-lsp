#!/usr/bin/env python3
"""Cut the given tests out of tcl-compiler src.
usage: cut.py NAMES.json   where NAMES.json = {module_path: [test names]}
Uses report.json for module -> src file. Removes only #[test] items; drops a
test module (file or inline block) left with no #[test]."""
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(__file__))
import rsitems  # noqa: E402

SRC = "/home/user/tcl-lsp/rust/tcl-compiler/src/"
HERE = os.path.dirname(os.path.abspath(__file__))
report = json.load(open(HERE + "/report.json"))
want = json.load(open(sys.argv[1]))
MANUAL_PARENT = {
    "command_binding/original_advice_slot_tests.rs": ("command_binding/original_command_table.rs", "advice_slot_tests"),
}


def remove_tests(body, names):
    out = []
    removed = set()
    remaining = 0
    for s, e, t in rsitems.items(body):
        tn = rsitems.test_name(t)
        if tn and tn in names:
            removed.add(tn)
            continue
        if tn:
            remaining += 1
        out.append(t)
    return "".join(out), removed, remaining


def drop_mod_decl(parent, name):
    text = open(SRC + parent).read()
    pat = re.compile(r"^[ \t]*#\[cfg\(test\)\]\s*\n(?:[ \t]*#\[[^\n]*\]\s*\n)*[ \t]*(?:pub(?:\([a-z]+\))? )?mod\s+" + name + r"\s*;[ \t]*\n", re.M)
    new, n = pat.subn("", text, count=1)
    if n == 0:
        pat2 = re.compile(r"^[ \t]*(?:pub(?:\([a-z]+\))? )?mod\s+" + name + r"\s*;[ \t]*\n", re.M)
        new, n = pat2.subn("", text, count=1)
    assert n == 1, (parent, name)
    open(SRC + parent, "w").write(new)


def parent_of(f, mod):
    if f in MANUAL_PARENT:
        return MANUAL_PARENT[f]
    segs = mod.split("::")
    name = segs[-1]
    pm = "/".join(segs[:-1])
    for c in (pm + ".rs", pm + "/mod.rs"):
        if os.path.exists(SRC + c):
            return c, name
    raise SystemExit("no parent for %s" % mod)


NESTED_PARENTS = {"optimiser::propagation::tests", "registry_invocation::tests"}
done = {}
for mod, names in want.items():
    names = set(names)
    if not names:
        continue
    r = report[mod]
    f = r["file"]
    text = open(SRC + f).read()
    stem = os.path.basename(f)[:-3]
    last = mod.split("::")[-1]
    inline = not (stem == last or f in MANUAL_PARENT) or mod == "command_binding::source_analysis_cache::tests"
    if not inline:
        new, removed, remaining = remove_tests(text, names)
        if remaining == 0 and not re.search(r"#\[test\]", new) and mod not in NESTED_PARENTS:
            os.remove(SRC + f)
            p, n = parent_of(f, mod)
            drop_mod_decl(p, n)
            if f.endswith("/tests.rs") and os.path.isdir(SRC + f[:-3]):
                pass
        else:
            open(SRC + f, "w").write(new)
    else:
        m = re.search(r"^([ \t]*)#\[cfg\(test\)\]\s*\n(?:[ \t]*#\[[^\n]*\]\s*\n)*[ \t]*(?:pub(?:\([a-z]+\))? )?mod\s+" + last + r"\s*\{", text, re.M)
        b = m.end() - 1
        e = rsitems.match_brace(text, b)
        body = text[b + 1: e - 1]
        new, removed, remaining = remove_tests(body, names)
        incl = re.findall(r'include!\("([^"]+)"\)', body)
        if remaining == 0 and not re.search(r"#\[test\]", new):
            end = e
            if text[end:end + 1] == "\n":
                end += 1
            start = m.start()
            text = text[:start] + text[end:]
            for inc in incl:
                os.remove(os.path.join(os.path.dirname(SRC + f), inc))
        else:
            text = text[: b + 1] + new + text[e - 1:]
        open(SRC + f, "w").write(text)
    miss = names - removed
    if incl if inline else False:
        pass
    done[mod] = sorted(removed)
    if miss and not (inline and incl):
        print("MISSING", mod, sorted(miss))
print("cut", sum(len(v) for v in done.values()))
