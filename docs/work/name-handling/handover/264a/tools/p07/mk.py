#!/usr/bin/env python3
"""Build rw/<file>_add.rs from full/<file> for selected pending tests.

mk(file, spec, helpers=(), subs=()) where spec maps test -> list of private
identifiers to trim (empty list = keep as is), optionally
(idents, new_name).  helpers: names of non-test items to copy too.
subs: (old, new) text substitutions applied to every copied item."""
import os
import sys

sys.path.insert(0, os.path.dirname(__file__))
import rsitems  # noqa: E402
from trim import trim_test  # noqa: E402

S = os.path.dirname(os.path.abspath(__file__))


def mk(f, spec, helpers=(), subs=(), prefix=""):
    t = open(S + "/full/" + f).read()
    out = [prefix]
    seen = set()
    for s, e, x in rsitems.items(t):
        tn = rsitems.test_name(x)
        k, n = rsitems.item_name(x)
        if tn and tn in spec:
            v = spec[tn]
            new = None
            if isinstance(v, tuple):
                v, new = v
            if v:
                x = trim_test(x, v)
            if new:
                x = x.replace("fn %s(" % tn, "fn %s(" % new, 1)
            for a, b in subs:
                x = x.replace(a, b)
            out.append(x)
            seen.add(tn)
        elif not tn and n in helpers:
            for a, b in subs:
                x = x.replace(a, b)
            out.append(x)
    missing = set(spec) - seen
    assert not missing, missing
    base = f.replace("/", "__")[:-3]
    open(S + "/rw/" + base + "_add.rs", "w").write("".join(out))
    return len(seen)
