#!/usr/bin/env python3
"""P06 extractor: build the -it files for every in-scope test module and a
plan of src cuts.  Writes the -it files directly; with --cut also edits src.

usage: extract.py [--cut]
"""
import collections
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(__file__))
import rsitems  # noqa: E402

ROOT = "/home/user/tcl-lsp/"
SRC = ROOT + "rust/tcl-compiler/src/"
DST = ROOT + "rust/tcl-compiler-it/tests/p06_draft/unit_p06/"
HERE = os.path.dirname(os.path.abspath(__file__))

MANUAL = {
    "command_binding::declaration_layout::logical_purpose_tests": "command_binding/logical_purpose_tests.rs",
}

scope = collections.defaultdict(set)  # module path -> test fn names
modfile = {}
for line in open(HERE + "/tests.tsv"):
    p = line.rstrip("\n").split("\t")
    segs = p[0].split("::")
    mod = "::".join(segs[:-1])
    scope[mod].add(segs[-1])
    f = MANUAL.get(mod, p[2])
    if f != "?":
        modfile[mod] = f

PUBLIC = {"command_binding", "command_binding::runtime_entry", "command_binding::trace_registrations", "command_binding::formal_topology", "command_binding::compiled_preflight", "command_binding::compiler_inventory"}


def public_path(mpath):
    segs = mpath.split("::")
    while segs and "::".join(segs) not in PUBLIC:
        segs.pop()
    return "tcl_compiler::" + "::".join(segs) if segs else "tcl_compiler"


NESTED = ["command_binding::declaration_flow::tests", "command_binding::materialized_footprint::tests"]


def out_name(mod):
    s = mod[len("command_binding::"):]
    for n in NESTED:
        if mod.startswith(n + "::"):
            return n[len("command_binding::"):-len("::tests")].replace("::", "_") + "/" + mod[len(n) + 2:] + ".rs"
    if s.endswith("::tests"):
        s = s[: -len("::tests")]
    return s.replace("::", "_") + ".rs"


def rewrite_paths(text, mod, depth):
    """mod: crate path of the moved root test module. depth: nesting of text."""
    msegs = mod.split("::")
    if depth == 0:
        text = transform_uses(text, mod)


    def sup(m):
        k = m.group(0).count("super::")
        if k <= depth:
            return m.group(0)
        up = k - depth
        target = "::".join(msegs[:-up])
        return public_path(target) + "::"

    text = re.sub(r"(?<![\w:])(?:super::)+", sup, text)
    text = re.sub(r"(?<![\w$:])crate::", "tcl_compiler::", text)
    # crate::command_binding::private::X -> leave; compiler suggestions fix.
    return text


def add_install(s):
    out = []
    pos = 0
    for m in re.finditer(r"#\[test\]", s):
        if m.start() < pos:
            continue
        f = re.compile(r"\bfn\s+\w+").search(s, m.end())
        j = f.end()
        d = 0
        while True:
            r = rsitems.skip_token(s, j) if s[j] in "/\"'br" else None
            if r is not None:
                j = r
                continue
            if s[j] in "([<":
                d += 1
            elif s[j] in ")]>" and not (s[j] == ">" and s[j - 1] == "-"):
                d -= 1
            elif s[j] == "{" and d <= 0:
                break
            j += 1
        out.append(s[pos: j + 1])
        out.append("\n    crate::install_surfaces();")
        pos = j + 1
    out.append(s[pos:])
    return "".join(out)


def header_split(text):
    lines = text.split("\n")
    k = 0
    while k < len(lines) and lines[k].startswith("//") and not lines[k].startswith("//!"):
        k += 1
    return "\n".join(lines[:k]), "\n".join(lines[k:])


def find_inline(text, name):
    m = re.search(
        r"^([ \t]*)#\[cfg\(test\)\]\s*\n(?:[ \t]*#\[[^\n]*\]\s*\n)*[ \t]*(?:pub(?:\([a-z]+\))? )?mod\s+" + name + r"\s*\{",
        text,
        re.M,
    )
    if not m:
        return None
    b = m.end() - 1
    e = rsitems.match_brace(text, b)
    return m.start(), b + 1, e - 1, e


def string_ranges(s):
    out = []
    i = 0
    while i < len(s):
        if s[i] in "\"'rb/":
            j = rsitems.skip_token(s, i)
            if j is not None:
                if not s.startswith("//", i) and not s.startswith("/*", i):
                    out.append((i, j))
                i = j
                continue
        i += 1
    return out


def dedent(b, n=4):
    rs = string_ranges(b)
    lines = b.split("\n")
    pos = 0
    res = []
    for l in lines:
        inside = any(s < pos < e for s, e in rs)
        res.append(l[n:] if (l.startswith(" " * n) and not inside) else l)
        pos += len(l) + 1
    return "\n".join(res)


def split_tests(body, names):
    """Return (moved_text, remaining_body, moved_names, all_test_names)."""
    its = rsitems.items(body)
    moved = []
    keep = []
    got = set()
    alltests = set()
    for s, e, t in its:
        tn = rsitems.test_name(t)
        if tn:
            alltests.add(tn)
        if tn and tn in names:
            moved.append(t)
            got.add(tn)
        elif tn:
            keep.append(t)
        else:
            moved.append(t)
            keep.append(t)
    return "".join(moved), "".join(keep), got, alltests



CRATES = None


def extern_crates():
    global CRATES
    if CRATES is None:
        CRATES = {"std", "core", "alloc", "rustc_hash", "smallvec", "indexmap", "serde", "serde_json", "num_bigint", "num_traits", "rayon", "once_cell", "hashbrown", "bitflags", "regex", "memchr"}
        for l in open(ROOT + "rust/tcl-compiler/Cargo.toml"):
            mm = re.match(r"^([A-Za-z0-9_-]+)\s*=", l)
            if mm:
                CRATES.add(mm.group(1).replace("-", "_"))
    return CRATES


def flatten_use(tree):
    """'a::{b, c::{d as e, *}}' -> ['a::b', 'a::c::d as e', 'a::c::*']"""
    tree = re.sub(r"\s+", " ", tree).strip()
    out = []

    def rec(prefix, t):
        t = t.strip()
        if not t:
            return
        i = t.find("{")
        if i < 0:
            seg = t
            if seg == "self":
                out.append(prefix.rstrip(":").rstrip(":"))
            else:
                out.append(prefix + seg)
            return
        assert t.endswith("}"), t
        head = t[:i]
        inner = t[i + 1: -1]
        parts = []
        d = 0
        cur = ""
        for ch in inner:
            if ch == "{":
                d += 1
            elif ch == "}":
                d -= 1
            if ch == "," and d == 0:
                parts.append(cur)
                cur = ""
            else:
                cur += ch
        parts.append(cur)
        for pt in parts:
            rec(prefix + head, pt)

    rec("", tree)
    return [o for o in out if o]


def mod_file(mpath):
    base = SRC + mpath.replace("::", "/")
    for c in (base + ".rs", base + "/mod.rs"):
        if os.path.exists(c):
            return c
    return None


_IMP = {}


def imports_of(mpath):
    """name -> absolute path imported by module mpath's top-level uses."""
    if mpath in _IMP:
        return _IMP[mpath]
    _IMP[mpath] = {}
    f = mod_file(mpath)
    if not f:
        return {}
    d = {}
    for line in parent_uses(mpath, f, resolve=False):
        path = line[4:line.index(";")]
        if " as " in path:
            path, name = path.split(" as ")
        else:
            name = path.split("::")[-1]
        if name != "*":
            d[name] = path
    _IMP[mpath] = d
    return d


def resolve(path, depth=0):
    if depth > 8 or not path.startswith("tcl_compiler::"):
        return path
    segs = path.split("::")[1:]
    mod, name = "::".join(segs[:-1]), segs[-1]
    if not mod:
        return path
    d = imports_of(mod)
    if name in d and d[name] != path:
        return resolve(d[name], depth + 1)
    return path


def transform_uses(text, mod):
    """Rewrite the moved module's own top-level use items, flattened and resolved."""
    out = []
    for s, e, t in rsitems.items(text):
        code = rsitems.strip_leading_comments(t)
        mm = re.match(r"(?:pub(?:\([^)]*\))?\s+)?use\s+([\s\S]*?);\s*$", code.strip())
        if mm and "#[" not in code.split("use", 1)[0]:
            lines = parent_uses(mod, None, text_override=t)
            out.append("\n".join(l.replace(" // p06-parent-use", "") for l in lines) + "\n")
        else:
            out.append(t)
    return "".join(out)


def parent_uses(parent_mod, parent_file, skip_test_mod=None, resolve=True, text_override=None):
    text = text_override if text_override is not None else open(parent_file).read()
    res = []
    for s, e, t in rsitems.items(text):
        code = rsitems.strip_leading_comments(t)
        mm = re.match(r"((?:#\[[^\]]*\]\s*)*)(?:pub(?:\([^)]*\))?\s+)?use\s+([\s\S]*?);\s*$", code.strip())
        if not mm:
            continue
        for path in flatten_use(mm.group(2)):
            first = path.split("::")[0].split(" ")[0]
            if first == "crate":
                path = "tcl_compiler" + path[len("crate"):]
            elif first == "super":
                k = 0
                rest = path
                while rest.startswith("super::"):
                    rest = rest[7:]
                    k += 1
                segs = parent_mod.split("::")
                path = "tcl_compiler::" + "::".join(segs[:-k] + [rest]) if len(segs) > k else "tcl_compiler::" + rest
            elif first == "self":
                path = "tcl_compiler::" + parent_mod + path[4:]
            elif first.lstrip(":") in extern_crates():
                pass
            else:
                path = "tcl_compiler::" + parent_mod + "::" + path
            if path.endswith("::*") and path.startswith("tcl_compiler::"):
                path = public_path(path[len("tcl_compiler::"):-3]) + "::*"
            if resolve:
                alias = ""
                if " as " in path:
                    path, alias = path.split(" as ")
                    alias = " as " + alias
                path = globals()["resolve"](path) + alias
            res.append("use %s; // p06-parent-use" % path)
    return res



def inject(text, uses):
    """Put the parent's flattened imports after the moved module's first use line."""
    block = "\n".join(uses) + "\n"
    m = re.search(r"^use [^\n]*\n", text, re.M)
    if m:
        return text[: m.start()] + block + text[m.start():]
    m = re.search(r"^(#\[|fn |mod |const |struct |enum |static |impl |type |macro_rules)", text, re.M)
    pos = m.start() if m else 0
    return text[:pos] + block + "\n" + text[pos:]

NOTE = "//! Moved from `tcl-compiler/src/{f}` (item 264a): these tests read the\n//! command registry, so they run here with the shipped surfaces installed.\n"

plan = []  # (src file, action, new text or None)
written = {}
report = {}
srcedits = collections.defaultdict(list)  # file -> [(start,end,replacement)]
wholes = []
for mod in sorted(scope):
    names = scope[mod]
    f = modfile[mod]
    text = open(SRC + f).read()
    stem = os.path.basename(f)[:-3]
    last = mod.split("::")[-1]
    whole = stem == last or f == MANUAL.get(mod)
    out = out_name(mod)
    if whole:
        header, body = header_split(text)
        moved, keep, got, allt = split_tests(body, names)
        nest = [n for n in NESTED if mod.startswith(n + "::")]
        if nest:
            new = rewrite_paths(moved, nest[0], 1)
        else:
            new = rewrite_paths(moved, mod, 0)
            pm = "::".join(mod.split("::")[:-1])
            pf = mod_file(pm)
            new = inject(new, parent_uses(pm, pf))
        content = header + "\n" + new
        if got == allt:
            wholes.append(f)
            srcedits[f].append(("delete",))
        else:
            srcedits[f].append(("replace", header + "\n" + keep))
    else:
        loc = find_inline(text, last)
        assert loc, (mod, f)
        st, bs, be, en = loc
        body = dedent(text[bs:be])
        moved, keep, got, allt = split_tests(body, names)
        new = rewrite_paths(moved, mod, 0)
        new = inject(new, parent_uses("::".join(mod.split("::")[:-1]), SRC + f))
        header, _ = header_split(text)
        content = header + "\n\n" + NOTE.format(f=f) + "\n" + new.strip("\n") + "\n"
        if got == allt:
            srcedits[f].append(("cut", st, en))
        else:
            ind = " " * 4
            kept = "\n".join((ind + l) if l.strip() else l for l in keep.split("\n"))
            srcedits[f].append(("cutkeep", bs, be, "\n" + kept.strip("\n") + "\n"))
    for inc in re.findall(r'include!\("([^"]+)"\)', moved):
        itext = open(os.path.join(os.path.dirname(SRC + f), inc)).read()
        _, _, g2, a2 = split_tests(header_split(itext)[1], names)
        got |= g2
        allt |= a2
        ih, ib = header_split(itext)
        written[os.path.join(os.path.dirname(out), inc).lstrip("/")] = add_install(ih + "\n" + rewrite_paths(ib, mod, 0))
        srcedits[os.path.join(os.path.dirname(f), inc)].append(("delete",))
    missing = names - got
    assert not missing, (mod, missing)
    content = add_install(content)
    written[out] = content
    report[mod] = {"file": f, "out": out, "moved": sorted(got), "left": sorted(allt - got)}

json.dump(report, open(HERE + "/report.json", "w"), indent=1)
json.dump({k: [list(x) for x in v] for k, v in srcedits.items()}, open(HERE + "/srcedits.json", "w"), indent=1)
for n in NESTED:
    pf = mod_file(n)
    h, b = header_split(open(pf).read())
    pm = "::".join(n.split("::")[:-1])
    written[out_name(n)] = h + "\n" + inject(rewrite_paths(b, n, 0), parent_uses(pm, mod_file(pm)))
for out, c in written.items():
    path = DST + out
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "w").write(c)
print(len(written), "files;", sum(len(r["moved"]) for r in report.values()), "tests")
for m, r in report.items():
    if r["left"]:
        print("partial", m, len(r["moved"]), "left", len(r["left"]))
