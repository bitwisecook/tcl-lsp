#!/usr/bin/env python3
import json, re, sys
from pathlib import Path
from collections import Counter, OrderedDict
root = Path(__file__).resolve().parent.parent
sec = {}; cur = '?'
for line in (root / 'scripts/snippets.py').read_text().splitlines():
    m = re.match(r'# ---- (.*?) ----', line)
    if m: cur = m.group(1); continue
    m = re.match(r"[br]\('([^']+)'", line)
    if m: sec[m.group(1)] = cur
sc = json.load(open(root / 'results/scores.json'))
def cat(stem):
    return sec[stem[4:-2]]
for d in sys.argv[1:] or ['tcl8.6']:
    print(f'\n### {d}: TP/TN/FP/FN/IND per binary (all 514 fixtures)\n')
    print('| binary | TP | TN | FP | FN | IND |'); print('|---|---:|---:|---:|---:|---:|')
    for b in ('base0', 'base1', 'fixed'):
        c = Counter(); 
        for v in sc[b][d].values(): c['FN' if v.startswith('FN') else v] += 1
        print(f"| {b} | {c['TP']} | {c['TN']} | {c['FP']} | {c['FN']} | {c['IND']} |")
    cats = OrderedDict()
    for st in sc['fixed'][d]: cats.setdefault(cat(st), []).append(st)
    print(f'\n#### {d} by category (cells: TP/TN/FP/FN/IND; base0 | base1 | fixed)\n')
    print('| category | n | base0 | base1 | fixed |'); print('|---|---:|---|---|---|')
    for k, sts in cats.items():
        cells = []
        for b in ('base0', 'base1', 'fixed'):
            c = Counter('FN' if sc[b][d][s].startswith('FN') else sc[b][d][s] for s in sts)
            cells.append('/'.join(str(c[x]) for x in ('TP', 'TN', 'FP', 'FN', 'IND')))
        print(f'| {k} | {len(sts)} | ' + ' | '.join(cells) + ' |')
