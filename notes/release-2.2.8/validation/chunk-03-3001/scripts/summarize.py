#!/usr/bin/env python3
"""Summarise results/cmp-PROFILE.json and the opt outputs: totals, mismatches, fold differences.

usage: summarize.py PROFILE  -> results/summary-PROFILE.json and a text summary on stdout
"""
import json, sys
from collections import Counter, defaultdict
from pathlib import Path

root = Path(__file__).resolve().parent.parent
profile = sys.argv[1]
cmp_ = json.loads((root / 'results' / f'cmp-{profile}.json').read_text())
orig = json.loads((root / 'results' / 'orig.json').read_text())
VERS = ['8.4', '8.5', '8.6', '9.0', '9.1']


def opt(label, v, n):
    d = root / 'results' / 'opt' / label / profile / f'tcl{v}'
    t = d / f'{n}.tcl'
    c = d / f'{n}.codes'
    return (t.read_text() if t.exists() else None, c.read_text().split() if c.exists() else [])


summary = {'profile': profile, 'labels': {}, 'mismatch': defaultdict(list), 'foldiff': []}
for label, byv in cmp_.items():
    cnt = Counter(); per = defaultdict(Counter)
    for v, d in byv.items():
        for n, e in d.items():
            cnt[e['status']] += 1; per[v][e['status']] += 1
            if e['status'] == 'MISMATCH':
                summary['mismatch'][label].append({'v': v, 'name': n, 'orig_out': e['orig_out'], 'opt_out': e['opt_out'],
                                                   'orig_err': e['orig_err'], 'opt_err': e['opt_err']})
    summary['labels'][label] = {'total': dict(cnt), 'per_version': {v: dict(c) for v, c in per.items()}}

names = sorted({n for d in cmp_.get('fixed', {}).values() for n in d})
rows = []
for v in VERS:
    for n in names:
        ft, fc = opt('fixed', v, n)
        bt, bc = opt('base', v, n)
        if ft is None or bt is None:
            continue
        if ft != bt:
            fs = cmp_['fixed'][v][n]['status']; bs = cmp_['base'][v][n]['status']
            rows.append({'v': v, 'name': n, 'fixed_codes': fc, 'base_codes': bc, 'fixed_status': fs, 'base_status': bs,
                         'orig_ok': orig[v][n]['rc'] == 0, 'orig_out': orig[v][n]['out'][:300]})
summary['foldiff'] = rows
summary['orig_fail'] = {v: sum(1 for n in names if orig[v][n]['rc'] != 0) for v in VERS}
summary['mismatch'] = dict(summary['mismatch'])
(root / 'results' / f'summary-{profile}.json').write_text(json.dumps(summary, indent=1))

print('profile', profile)
for l, s in summary['labels'].items():
    print(l, s['total'], s['per_version'])
print('orig non-zero exits per version:', summary['orig_fail'])
fx_only = defaultdict(list); bs_only = defaultdict(list); both = defaultdict(list)
fm = {(m['v'], m['name']) for m in summary['mismatch'].get('fixed', [])}
bm = {(m['v'], m['name']) for m in summary['mismatch'].get('base', [])}
print('mismatch fixed:', len(fm), 'base:', len(bm), 'fixed-only:', len(fm - bm), 'base-only:', len(bm - fm), 'both:', len(fm & bm))
for k in sorted(fm - bm):
    print('  FIXED-ONLY', k)
for k in sorted(bm - fm):
    print('  BASE-ONLY', k)
for k in sorted(fm & bm):
    print('  BOTH', k)
print('rewrite differs fixed vs base:', len(rows), 'cells,', len({r['name'] for r in rows}), 'fixtures')
c = Counter((tuple(r['fixed_codes']) != tuple(r['base_codes'])) for r in rows)
print(' code-set differs:', c)
