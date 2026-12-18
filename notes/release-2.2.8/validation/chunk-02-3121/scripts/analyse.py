#!/usr/bin/env python3
"""analyse.py NAME : classify per binary x dialect (TP/TN/FP/FN/IND) vs the same-release tclsh, tabulate, list base->fixed changes.
Writes results/NAME-scores.json, results/NAME-summary.md, results/NAME-changes.tsv"""
import json, re, sys
from collections import Counter
from pathlib import Path
root = Path(__file__).resolve().parent.parent
name = sys.argv[1]
oracle = json.load(open(root / f'results/{name}-oracle.json'))
bins = [b for b in ('base0', 'base', 'fixed') if (root / f'results/{name}-cli-{b}.json').exists()]
cli = {b: json.load(open(root / f'results/{name}-cli-{b}.json')) for b in bins}
nrx = re.compile(r"Variable '([^']+)'")
def bn(n): return re.split(r'[(\s]', n)[0]
def classify(stem, ver, diags):
    o = oracle[stem][ver]; names = [bn(nrx.search(x['message']).group(1)) for x in diags]
    if o['kind'] == 'FAIL': return 'TP' if o['var'] in names else ('FN-wrongname' if names else 'FN')
    if o['kind'] == 'OK': return 'FP' if names else 'TN'
    return 'IND'
sc = {b: {d: {s: classify(s, d[3:], cli[b][d].get(s, [])) for s in oracle} for d in cli[b]} for b in bins}
json.dump(sc, open(root / f'results/{name}-scores.json', 'w'), indent=1)
md = [f'### {name}: {len(oracle)} fixtures, classification vs same-release tclsh\n', '| dialect | binary | TP | TN | FP | FN | IND |', '|---|---|---:|---:|---:|---:|---:|']
for d in sorted(next(iter(sc.values()))):
    for b in bins:
        c = Counter('FN' if v.startswith('FN') else v for v in sc[b][d].values())
        md.append(f'| {d} | {b} | {c["TP"]} | {c["TN"]} | {c["FP"]} | {c["FN"]} | {c["IND"]} |')
chg = []
for pair in (('base', 'fixed'), ('base0', 'base'), ('base0', 'fixed')):
    if pair[0] not in bins or pair[1] not in bins: continue
    for d in sc[pair[1]]:
        for s in oracle:
            a, b2 = sc[pair[0]][d][s], sc[pair[1]][d][s]
            wa = sorted(x['message'] for x in cli[pair[0]][d].get(s, [])); wb = sorted(x['message'] for x in cli[pair[1]][d].get(s, []))
            if a != b2 or wa != wb:
                chg.append((f'{pair[0]}->{pair[1]}', d, s, a, b2, len(wa), len(wb)))
with open(root / f'results/{name}-changes.tsv', 'w') as f:
    f.write('pair\tdialect\tfixture\tclass_from\tclass_to\tn_w210_from\tn_w210_to\n')
    for r in chg: f.write('\t'.join(map(str, r)) + '\n')
cc = Counter((r[0], r[3], r[4]) for r in chg if r[3] != r[4])
md.append('\nClassification changes (count over all dialect x fixture):\n')
for k, v in sorted(cc.items()): md.append(f'- {k[0]}: {k[1]} -> {k[2]}: {v}')
nw = Counter(r[0] for r in chg if r[3] == r[4])
md.append('\nSame class but different W210 set: ' + str(dict(nw)))
(root / f'results/{name}-summary.md').write_text('\n'.join(md) + '\n'); print('\n'.join(md))
