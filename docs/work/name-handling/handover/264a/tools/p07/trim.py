#!/usr/bin/env python3
"""Trim helper: drop statements that mention private identifiers from a test.

usage (module): trim_test(text, idents) -> text
Statements are split at `;` on brace depth 1 of the fn body (and recursively
inside for/if blocks one level down).  A statement mentioning any ident
(as `.ident`, `ident(` or `::ident`) is removed."""
import os
import re
import sys

sys.path.insert(0, os.path.dirname(__file__))
import rsitems  # noqa: E402


def split_stmts(body):
    """Split a block body into statements (keeping text), at depth-0 `;` or
    after a depth-0 `{...}` block that ends a statement (for/if/loop)."""
    out = []
    i = 0
    n = len(body)
    start = 0
    depth = 0
    while i < n:
        t = rsitems.skip_token(body, i) if body[i] in "/\"'br" else None
        if t is not None:
            i = t
            continue
        c = body[i]
        if c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1
            if depth == 0 and c == "}":
                # block statement end?  if next non-ws char is not '.', ';', ')' , ',' or 'else'
                j = i + 1
                while j < n and body[j] in " \t\r\n":
                    j += 1
                rest = body[j:j + 4]
                if j >= n or not (body[j] in ".;),?" or rest.startswith("else")):
                    head = rsitems.strip_leading_comments(body[start:i + 1]).lstrip()
                    if re.match(r"(for|if|while|loop|match|unsafe|\{)\b", head) or head.startswith("{"):
                        out.append(body[start:i + 1])
                        start = i + 1
        elif c == ";" and depth == 0:
            out.append(body[start:i + 1])
            start = i + 1
        i += 1
    if body[start:].strip():
        out.append(body[start:])
    else:
        out.append(body[start:])
    return out


def mentions(stmt, idents):
    stmt = re.sub(r"//[^\n]*", "", stmt)
    for ident in idents:
        if re.search(r"(\.|::|\b)%s\b" % re.escape(ident), stmt):
            return True
    return False


def bound_names(stmt):
    st = rsitems.strip_leading_comments(stmt).strip()
    m = re.match(r"let\s+(?:mut\s+)?(.+?)\s*(?::[^=]+)?=", st, re.S)
    if not m:
        return set()
    return set(re.findall(r"[A-Za-z_]\w*", m.group(1))) - {"mut", "ref", "Some", "None", "Ok", "Err"}


def trim_block(body, idents):
    idents = list(idents)
    stmts = split_stmts(body)
    kept = []
    for s in stmts:
        st = rsitems.strip_leading_comments(s).strip()
        if re.match(r"(for|if|while|loop)\b", st) and st.endswith("}"):
            # recurse into the final block
            k = s.find("{", s.find(st[:3]))
            # find the block brace that starts the body: the first '{' at depth 0 after the header
            m = _body_brace(s[s.find(st[:3]):]) + s.find(st[:3])
            if m is not None:
                inner = s[m + 1: s.rfind("}")]
                if not mentions(s[:m], idents):
                    new_inner = trim_block(inner, idents)
                    if new_inner.strip():
                        kept.append(s[: m + 1] + new_inner + s[s.rfind("}"):])
                    continue
        if mentions(s, idents):
            for name in bound_names(s):
                if name not in idents and not name[0].isupper():
                    idents.append(name)
            continue
        kept.append(s)
    return "".join(kept)


def _body_brace(s):
    depth = 0
    i = 0
    n = len(s)
    while i < n:
        t = rsitems.skip_token(s, i) if s[i] in "/\"'br" else None
        if t is not None:
            i = t
            continue
        c = s[i]
        if c in "([":
            depth += 1
        elif c in ")]":
            depth -= 1
        elif c == "{" and depth == 0:
            # struct literal inside header like `for x in [A {..}]` are within [] so depth>0
            return i
        i += 1
    return None


def trim_test(text, idents):
    i = text.find("{", text.find("fn "))
    # skip to body brace (after signature)
    i = _body_brace(text[text.find("fn "):]) + text.find("fn ")
    j = text.rfind("}")
    return text[: i + 1] + trim_block(text[i + 1: j], idents) + text[j:]


if __name__ == "__main__":
    src = open(sys.argv[1]).read()
    print(trim_test(src, sys.argv[2:]))
