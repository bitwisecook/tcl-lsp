#!/usr/bin/env python3
"""corpus_compare.py : W210 differential over the 957-file corpus (tcl8.6 dialect).
base0 = e8bf0787 and 899dcbed ('prev') from the previous validator's per-file json (same CLI, same dialect);
fixed = ed81f841 and base = 504254ba from this run (S1 = the 137 files with any W210 in base0 or prev-fixed; sample = 160 seeded-random others)."""
import glob, json, os, sys
from pathlib import Path
root = Path(__file__).resolve().parent.parent
P = '/home/user/audit/notes/release-2.2.8/validation/chunk-02-2954-2658/results/'
def prev(d):
    r = {}
    for f in glob.glob(P + d + '/*.json'):
        for e in json.load(open(f)):
            r[e['file']] = sorted((x['line'], x['column'], x['message'].split("'")[1]) for x in e['diagnostics'] if x['code'] == 'W210')
    return r
b0 = prev('corpus-base0'); p899 = prev('corpus-fixed')
def new(tag, b):
    p = root / f'results/corpus{tag}-{b}.json'
    if not p.exists(): return {}
    return {f: sorted((x[0], x[1], x[2].split("'")[1]) for x in v['w210']) for f, v in json.load(open(p)).items()}
fx = {**new('-s1', 'fixed'), **new('-sample', 'fixed')}; bs = new('-s1', 'base')
done = set(fx)
print('files run on fixed:', len(fx), '(S1', len(new('-s1', 'fixed')), ', sample', len(new('-sample', 'fixed')), '); base:', len(bs))
S1 = [l.strip() for l in open(root / 'results/corpus-s1.txt')]
# 1. fixed vs base0 (all files run on fixed)
newv = [(f, w) for f in sorted(fx) for w in fx[f] if w not in b0[f]]
lost = [(f, w) for f in sorted(fx) for w in b0[f] if w not in fx[f]]
print('fixed vs base0 (e8bf0787): new', len(newv), 'lost', len(lost), ' totals on files run: base0', sum(len(b0[f]) for f in fx), 'fixed', sum(len(v) for v in fx.values()))
for f, w in newv: print('  NEW ', f.replace('/home/user/', ''), w)
for f, w in lost: print('  LOST', f.replace('/home/user/', ''), w)
# 2. 14 introduced by #3092 (899dcbed vs base0) and 4 gone
d = json.load(open(P + 'corpus-diff.json'))
print('\nprev 14 new (#3092 era, 899dcbed vs e8bf0787):')
still = 0
for f, w in d['new']:
    tup = (w[0], w[1], w[2].split("'")[1])
    s = tup in fx.get(f, [])
    still += s
    print('  ', 'STILL ' if s else 'GONE  ', f.replace('/home/user/', ''), tup, '| base(504254ba):', 'present' if tup in bs.get(f, []) else ('absent' if f in bs else 'n/a'))
print('  still present on fixed:', still, 'of', len(d['new']))
print('prev 4 gone (899dcbed vs e8bf0787):')
for f, w in d['gone']:
    tup = (w[0], w[1], w[2].split("'")[1]); print('  ', 'still gone' if tup not in fx.get(f, []) else 'BACK', f.replace('/home/user/', ''), tup)
# 3. fixed vs base (files where both ran)
both = sorted(set(fx) & set(bs))
nb = [(f, w) for f in both for w in fx[f] if w not in bs[f]]; lb = [(f, w) for f in both for w in bs[f] if w not in fx[f]]
print('\nfixed vs base (504254ba) on', len(both), 'files: new', len(nb), 'lost', len(lb))
for f, w in nb: print('  NEW ', f.replace('/home/user/', ''), w)
for f, w in lb: print('  LOST', f.replace('/home/user/', ''), w)
# 4. fixed vs prev 899dcbed
n2 = [(f, w) for f in fx for w in fx[f] if w not in p899[f]]; l2 = [(f, w) for f in fx for w in p899[f] if w not in fx[f]]
print('\nfixed vs 899dcbed (previous validation head): new', len(n2), 'lost', len(l2))
