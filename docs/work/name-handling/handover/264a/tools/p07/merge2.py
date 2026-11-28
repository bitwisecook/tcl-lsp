#!/usr/bin/env python3
"""Append trimmed pending tests (trims.json, after>0, or names in argv list file)
plus the helpers they need from full/ to the draft files."""
import json, os, re, sys
S = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, S)
import rsitems
D = '/home/user/tcl-lsp/rust/tcl-compiler-it/tests/p07_draft/unit_p07/'
trims = json.load(open(S + '/trims.json'))
only = set(open(sys.argv[1]).read().split()) if len(sys.argv) > 1 else None
added = 0
for f, tests in trims.items():
    chosen = {t: d for t, d in tests.items() if (only is None and d['after'] > 0) or (only is not None and f + '::' + t in only)}
    if not chosen:
        continue
    cur = open(D + f).read() if os.path.exists(D + f) else None
    have = set()
    if cur is not None:
        for s, e, x in rsitems.items(cur):
            k, n = rsitems.item_name(x)
            tn = rsitems.test_name(x)
            have.add(tn or n)
    full = open(S + '/full/' + f).read()
    helpers = {}
    uses = []
    for s, e, x in rsitems.items(full):
        k, n = rsitems.item_name(x)
        if rsitems.test_name(x):
            continue
        if k == 'use':
            uses.append(x)
            continue
        if n and n not in have and k in ('fn', 'struct', 'enum', 'const', 'static', 'type', 'impl', 'macro_rules!'):
            helpers.setdefault(n, []).append(x)
    text = ''.join(d['text'] for d in chosen.values())
    need = []
    changed = True
    while changed:
        changed = False
        for n, xs in helpers.items():
            if n in need:
                continue
            if re.search(r'\b%s\b' % re.escape(n), text):
                need.append(n)
                text += ''.join(xs)
                changed = True
    out = cur
    if out is None:
        # new file: header + uses from full
        head = full.split('\nuse ', 1)[0]
        out = head.rstrip('\n') + '\n\n' + ''.join(uses)
    for n in need:
        out = out.rstrip('\n') + '\n' + ''.join(helpers[n])
    for t, d in chosen.items():
        out = out.rstrip('\n') + '\n' + d['text']
        added += 1
    open(D + f, 'w').write(out.rstrip('\n') + '\n')
print('added', added)
