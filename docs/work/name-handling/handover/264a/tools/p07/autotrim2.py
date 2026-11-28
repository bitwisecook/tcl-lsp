#!/usr/bin/env python3
"""Trim every pending test of private statements; write trims.json
{file: {test: {"idents":[..], "before":n, "after":m, "text":...}}}."""
import json, os, re, sys
S = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, S)
import rsitems
from trim import trim_test
P = 'rust/tcl-compiler-it/tests/p07_draft/unit_p07/'
pend = json.load(open(S + '/pending.json'))
em = json.load(open(S + '/errmap1.json'))
em2 = json.load(open(S + '/errmap.json'))

def idents(errs):
    out = set()
    for e in errs:
        for m in re.finditer(r"`([^`]+)`", e):
            seg = m.group(1).split('::')[-1]
            if re.fullmatch(r"[A-Za-z_]\w*", seg) and seg not in ('crate', 'self', 'super', 'tcl_compiler'):
                out.add(seg)
    return out

res = {}
for key, tests in pend.items():
    f = key[len(P):]
    t = open(S + '/full/' + f).read()
    items = {}
    for s, e, x in rsitems.items(t):
        tn = rsitems.test_name(x)
        if tn: items[tn] = x
    e = em.get(key, {}); e2 = em2.get(key, {})
    bad = dict(e.get('badhelpers', {})); bad.update(e2.get('badhelpers', {}))
    for tn in tests:
        d = e.get('broken', {}).get(tn) or e2.get('broken', {}).get(tn) or {'errs': [], 'helpers': []}
        ids = idents(d['errs'])
        for h in d['helpers']:
            if h not in ('tcl_compiler', 'crate'):
                ids.add(h)
        x = items[tn]
        new = trim_test(x, sorted(ids)) if ids else x
        a0 = len(re.findall(r'\bassert', x)); a1 = len(re.findall(r'\bassert', new))
        res.setdefault(f, {})[tn] = {'idents': sorted(ids), 'before': a0, 'after': a1, 'text': new}
json.dump(res, open(S + '/trims.json', 'w'), indent=1)
tot = sum(len(v) for v in res.values())
zero = sum(1 for v in res.values() for r in v.values() if r['after'] == 0)
full = sum(1 for v in res.values() for r in v.values() if r['after'] == r['before'])
print('tests', tot, 'no-assert-left', zero, 'untouched', full)
