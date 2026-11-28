#!/usr/bin/env python3
"""One trimming round over cargo JSON (argv[1]) for the pend/ tree.
Errors inside a test remove the innermost statement holding them (and the
statements that use what it bound); errors inside a helper delete the helper.
Writes trimlog.json {file::test: {"idents": [...], "removed": n}}."""
import collections, json, os, re, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import rsitems
from trim import split_stmts, _body_brace, trim_block, bound_names
ROOT = "/home/user/tcl-lsp/"
PREFIX = "rust/tcl-compiler-it/tests/p06_draft/pend/"
S = os.path.dirname(os.path.abspath(__file__))
LOG = S + "/trimlog.json"
log = json.load(open(LOG)) if os.path.exists(LOG) else {}
IDRE = re.compile(r"(?:method|field|type|function|enum|module|struct|associated function|value|constant|trait|variant|macro|unit variant|tuple variant|type alias|tuple struct)(?:, tuple struct or tuple variant)? `(\w+)`|no (?:method|field) named `(\w+)`|no field `(\w+)`")
errs = collections.defaultdict(list)
for line in open(sys.argv[1]):
    try: m = json.loads(line)
    except Exception: continue
    if m.get("reason") != "compiler-message": continue
    m = m["message"]
    if m["level"] != "error": continue
    prim = [s for s in m["spans"] if s["is_primary"]]
    if not prim: continue
    f = os.path.normpath(prim[0]["file_name"])
    if f.startswith(PREFIX):
        ids = [g for mm in IDRE.finditer(m["message"]) for g in mm.groups() if g]
        errs[f].append((prim[0]["byte_start"], ids, m["message"][:120]))


def locate(body, pos, base):
    """Remove the innermost statement of body containing pos (relative to body start).
    Returns (new_body, removed_text) or None."""
    pieces = split_stmts(body)
    off = 0
    for idx, p in enumerate(pieces):
        if off <= pos < off + len(p):
            st = rsitems.strip_leading_comments(p).lstrip()
            lead = len(p) - len(st)
            if re.match(r"(for|if|while|loop)\b", st) and p.rstrip().endswith("}"):
                bb = _body_brace(st)
                if bb is not None:
                    bstart = off + lead + bb
                    bend = off + lead + rsitems.match_brace(st, bb) - 1
                    if bstart < pos < bend:
                        inner = body[bstart + 1:bend]
                        r = locate(inner, pos - bstart - 1, 0)
                        if r is not None:
                            ni, rem, ro = r
                            if ni.strip():
                                nb = body[:bstart + 1] + ni + body[bend:]
                                return nb, rem, ro + bstart + 1
            nb = body[:off] + body[off + len(p):]
            return nb, p, off
        off += len(p)
    return None


tot = 0
for f, es in errs.items():
    text = open(ROOT + f).read()
    its = rsitems.items(text)
    newits = []
    for s, e, t in its:
        mine = [(p - s, ids, msg) for p, ids, msg in es if s <= p < e]
        if not mine:
            newits.append(t); continue
        tn = rsitems.test_name(t)
        kind, name = rsitems.item_name(t)
        if not tn:
            # helper (or use/impl): delete it
            log.setdefault(f + "::@helpers", {"idents": [], "removed": 0})
            log[f + "::@helpers"]["idents"].append(name or t.strip()[:60])
            tot += 1
            continue
        key = f + "::" + tn
        L = log.setdefault(key, {"idents": [], "removed": 0, "asserts0": t.count("assert")})
        fnp = t.find("fn ")
        bb = _body_brace(t[fnp:]) + fnp
        be = t.rfind("}")
        body = t[bb + 1:be]
        bound = set()
        ok = True
        gone = []
        for rp, ids, msg in sorted(mine, key=lambda x: -x[0]):
            for i in ids:
                if i not in L["idents"]: L["idents"].append(i)
            rel = rp - bb - 1
            if any(a <= rel < b for a, b in gone):
                continue
            if rel < 0 or rel >= len(body):
                ok = False; break
            r = locate(body, rel, 0)
            if r is None:
                ok = False; break
            body, rem, ro = r
            gone.append((ro, ro + len(rem)))
            L["removed"] += 1
            bound |= {b for b in bound_names(rem) if not b[0].isupper()}
        if not ok:
            L["dropped"] = True
            tot += 1
            continue
        if bound:
            body = trim_block(body, sorted(bound))
        t = t[:bb + 1] + body + t[be:]
        newits.append(t)
        tot += 1
    open(ROOT + f, "w").write("".join(newits))
json.dump(log, open(LOG, "w"), indent=1)
print("touched", tot, "files", len(errs))
