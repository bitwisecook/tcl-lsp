#!/usr/bin/env python3
"""Remove dead items and unused imports reported by
`cargo check --message-format=json` (stdin), only in the files named
(repo-relative, or dir prefixes ending in /). Repeat until clean."""
import json
import sys
from collections import defaultdict

sys.path.insert(0, __file__.rsplit("/", 1)[0])
import rsitems  # noqa: E402

ROOT = "/home/user/tcl-lsp/"
allowed = sys.argv[1:]


def ok(path):
    return any(path == a or (a.endswith("/") and path.startswith(a)) for a in allowed)


def item_end(s, i):
    n = len(s)
    k = i
    depth = 0
    while k < n:
        t = rsitems.skip_token(s, k)
        if t is not None:
            k = t
            continue
        c = s[k]
        if c in "([":
            depth += 1
        elif c in ")]":
            depth -= 1
        elif c == ";" and depth == 0:
            k += 1
            break
        elif c == "{" and depth == 0:
            k = rsitems.match_brace(s, k)
            r = rsitems.skip_ws_comments(s, k)
            if r < n and s[r] == ";":
                k = r + 1
            break
        k += 1
    e = s.find("\n", k)
    if e >= 0 and s[k:e].strip() == "":
        k = e + 1
    return k


def item_start(s, i):
    ls = s.rfind("\n", 0, i) + 1
    while ls > 0:
        prev = s.rfind("\n", 0, ls - 1) + 1
        line = s[prev:ls].strip()
        if line.startswith("#[") or (line.startswith("//") and not line.startswith("//!")):
            ls = prev
        else:
            break
    return ls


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
        continue
    code = (m.get("code") or {}).get("code")
    if code not in ("dead_code", "unused_imports"):
        continue
    for sp in m["spans"]:
        if not sp["is_primary"] or not ok(sp["file_name"]):
            continue
        if code == "unused_imports":
            sugg = []

            def walk(d):
                for x in d.get("spans", []):
                    if x.get("suggestion_applicability") == "MachineApplicable" and x.get("suggested_replacement") is not None:
                        sugg.append((x["byte_start"], x["byte_end"], x["suggested_replacement"]))
                for c in d.get("children", []):
                    walk(c)

            walk(m)
            for s_, e_, r_ in sugg:
                edits[sp["file_name"]].add(("repl", s_, e_, r_))
            break
        edits[sp["file_name"]].add(("item", sp["byte_start"], sp["byte_end"], ""))
        break

for f, es in edits.items():
    data = open(ROOT + f, "rb").read().decode()
    b = data.encode()
    ranges = []
    for kind, s_, e_, r_ in es:
        cs = len(b[:s_].decode())
        ce = len(b[:e_].decode())
        if kind == "item":
            ranges.append((item_start(data, cs), item_end(data, cs), ""))
        else:
            st, en = cs, ce
            if r_ == "":
                ls = data.rfind("\n", 0, st) + 1
                le = data.find("\n", en)
                le = len(data) if le < 0 else le + 1
                if data[ls:st].strip() == "" and data[en:le].strip() == "":
                    st, en = ls, le
                    prev = data.rfind("\n", 0, st - 1) + 1
                    if data[prev:st].strip().startswith(("#[cfg(test)]", "#[allow(")):
                        st = prev
            ranges.append((st, en, r_))
    ranges.sort(reverse=True)
    last = None
    for st, en, r_ in ranges:
        if last is not None and en > last:
            continue
        data = data[:st] + r_ + data[en:]
        last = st
    open(ROOT + f, "w").write(data)
    print(f"pruned {len(ranges)} in {f}")
for e in errors:
    print(e)
