#!/usr/bin/env python3
import json, os, re, collections, sys
D = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
VERS = ['8.4','8.5','8.6','9.0','9.1']
CODES = {'W230','W231','W232'}
meta = json.load(open(f'{D}/fixtures/p2_meta.json'))
truth = {}
INVALID = set()
for v in VERS:
    for line in open(f'{D}/raw/oracle_{v}.txt'):
        n, rest = line.split(' ', 1)
        m = re.search(r'EV=(\S*)', rest)
        ev = m.group(1) if m and 'EV=' in rest else ''
        truth[(n, v)] = {e.split(':')[0] for e in ev.split(',') if e} & CODES
        if 'TIMEOUT_OR_NONE' in rest: truth[(n, v)] = None
        if v == '8.6' and re.search(r'extra characters after close|missing close|unmatched', rest): INVALID.add(n)
def load(b, v):
    j = json.load(open(f'{D}/raw/p2_{b}_{v}.json'))
    return {os.path.basename(f)[:-4]: {d['code'] for d in ds} & CODES for f, ds in j.items()}
def cell(t, p):
    if t is None: return 'NA'
    tp = bool(t); pp = bool(p)
    return ('TP' if pp else 'FN') if tp else ('FP' if pp else 'TN')
rows = []
tot = {b: collections.Counter() for b in ('rc', 'rc5')}
for v in VERS:
    try: P = {b: load(b, v) for b in ('rc', 'rc5')}
    except Exception as e: print('missing', v, e); continue
    for n in sorted(meta):
        t = truth[(n, v)]
        if n in INVALID: t = None
        cb = cell(t, P['rc'].get(n)); cf = cell(t, P['rc5'].get(n))
        tot['rc'][cb] += 1; tot['rc5'][cf] += 1
        rows.append((n, v, sorted(t) if t is not None else None, sorted(P['rc'].get(n, [])), sorted(P['rc5'].get(n, [])), cb, cf))
print('invalid (tclsh 8.6 syntax error), excluded:', sorted(INVALID))
print('totals (fixture x version pairs):')
for b in tot: print(' ', 'base ' if b == 'rc' else 'fixed', dict(tot[b]))
chg = [r for r in rows if r[5] != r[6]]
print('changed cells:', len(chg), collections.Counter((r[5], r[6]) for r in chg))
# per-version
for v in VERS:
    c = {b: collections.Counter() for b in ('rc', 'rc5')}
    for r in rows:
        if r[1] == v: c['rc'][r[5]] += 1; c['rc5'][r[6]] += 1
    print(v, 'base', dict(c['rc']), 'fixed', dict(c['rc5']))
json.dump(rows, open(f'{D}/raw/p2_scored.json', 'w'))
with open(f'{D}/raw/p2_changed_cells.tsv', 'w') as f:
    for r in chg: f.write('\t'.join(map(str, r)) + '\n')
