import re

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


