#!/usr/bin/env python3
"""Move the in-scope tests of one tcl-codegen test module into an -it module.

usage: move.py SRC_FILE TEST_MOD_PATH SUPER_PATH OUT_FILE [--inline NAME]

TEST_MOD_PATH: the test module's path in the crate (as libtest names it), e.g.
  codegen::emitter::bytecoded::tests
SUPER_PATH: what `super` resolves to, e.g. tcl_codegen::codegen::emitter::bytecoded
--inline NAME: the tests are an inline `#[cfg(test)] mod NAME {}` in SRC_FILE.
"""
import re
import sys

sys.path.insert(0, __file__.rsplit("/", 1)[0])
import rsitems  # noqa: E402

SCR = __file__.rsplit("/", 1)[0]
args = sys.argv[1:]
inline = None
parent_uses = None
if "--parent-uses" in args:
    k = args.index("--parent-uses")
    parent_uses = args[k + 1]
    del args[k : k + 2]
if "--inline" in args:
    k = args.index("--inline")
    inline = args[k + 1]
    del args[k : k + 2]
src, modpath, superpath, out = args

failing = set(open(SCR + "/../fail_off.txt").read().split())
inscope = {n.rsplit("::", 1)[1] for n in failing if n.rsplit("::", 1)[0] == modpath}

text = open(src).read()
if inline:
    span = rsitems.find_inline_tests_mod(text, inline)
    assert span, "no inline mod"
    mstart, bstart, bend, mend = span
    body = text[bstart:bend]
else:
    # skip licence header
    m = re.match(r"(?:\s*//[^\n]*\n)*", text)
    hdr_end = m.end()
    body = text[hdr_end:]

its = rsitems.items(body)
moved, kept_src, helpers = [], [], []
for s, e, t in its:
    name = rsitems.test_name(t)
    if name is not None and name in inscope:
        moved.append(t)
        inscope.discard(name)
    elif name is not None:
        kept_src.append(t)
    else:
        helpers.append(t)
        kept_src.append(t)
assert not inscope, f"not found: {inscope}"

remaining_tests = sum(1 for t in kept_src if rsitems.test_name(t))


def to_it(t):
    grand = superpath.rsplit("::", 1)[0]
    t = re.sub(r"\bsuper::super::", grand + "::", t)
    t = re.sub(r"\bsuper::", superpath + "::", t)
    t = re.sub(r"\buse super::\*;", f"use {superpath}::*;", t)
    t = t.replace("crate::test_body_identity", "crate::body_identity")
    t = re.sub(r"\bcrate::(?!test_support|body_identity|install_surfaces|vm_compiled)", "tcl_codegen::", t)
    return t


def add_install(t):
    m = re.search(r"\bfn [A-Za-z0-9_]+\s*\(\s*\)[^{]*\{", t)
    return t[: m.end()] + "\n    crate::install_surfaces();" + t[m.end() :]


def uses_of(path):
    text = open(path).read()
    out = []
    grand = superpath.rsplit("::", 1)[0]
    for s_, e_, t in rsitems.items(text):
        code = rsitems.strip_leading_comments(t)
        if code.startswith("use ") or code.startswith("pub use ") or code.startswith("pub(crate) use "):
            code = re.sub(r"^pub(\([^)]*\))? ", "", code)
            code = re.sub(r"\bsuper::", grand + "::", code)
            code = re.sub(r"\bself::", superpath + "::", code)
            code = re.sub(r"\bcrate::", "tcl_codegen::", code)
            out.append("#[allow(unused_imports)]\n" + code.strip() + "\n")
    return "".join(out)


header = open("/home/user/tcl-lsp/rust/tcl-codegen-it/tests/it_3/main.rs").read().split("\n\n")[0]
it_body = (uses_of(parent_uses) if parent_uses else "") + "".join(to_it(h) for h in helpers) + "".join(add_install(to_it(t)) for t in moved)
it_body = re.sub(r"\buse super::\*;", f"use {superpath}::*;", it_body)
it_body = it_body.replace("use super::*;", f"use {superpath}::*;")
open(out, "w").write(header.rstrip() + "\n\n" + it_body.lstrip("\n"))

new_body = "".join(kept_src)
if inline:
    if remaining_tests == 0:
        text = text[:mstart].rstrip("\n") + "\n" + text[mend:].lstrip("\n")
        if not text.endswith("\n"):
            text += "\n"
    else:
        text = text[:bstart] + new_body + text[bend:]
else:
    if remaining_tests == 0:
        text = None
    else:
        text = text[:hdr_end] + new_body
if text is None:
    import os
    os.remove(src)
    print(f"REMOVED {src}")
else:
    open(src, "w").write(text)
print(f"moved {len(moved)} kept {remaining_tests} -> {out}")
