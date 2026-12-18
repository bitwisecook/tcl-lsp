#!/usr/bin/env python3
import json, re, sys
from pathlib import Path
from collections import Counter, defaultdict
root = Path(__file__).resolve().parent.parent
oracle = json.load(open(root / 'results/oracle.json'))
def load(n):
    p = root / f'results/cli-{n}.json'
    return json.load(open(p)) if p.exists() else None
def base(n): return re.split(r'[(\s]', n)[0]
name_rx = re.compile(r"Variable '([^']+)'")
def classify(stem, d, diags, ver):
    o = oracle[stem][ver]
    names = [base(name_rx.search(x['message']).group(1)) for x in diags]
    if o['kind'] == 'FAIL':
        if o['var'] in names: return 'TP'
        return 'FN-wrongname' if names else 'FN'
    if o['kind'] == 'OK':
        return 'FP' if names else 'TN'
    return 'IND'
def score(n):
    r = load(n)
    if r is None: return None
    out = {}
    for d, res in r.items():
        ver = d[3:]
        for stem in oracle:
            out.setdefault(d, {})[stem] = classify(stem, d, res.get(stem, []), ver)
    return out
if __name__ == '__main__':
    tabs = {}
    for n in ('base0', 'base1', 'fixed'):
        s = score(n)
        if s is None: continue
        tabs[n] = s
        print('==', n)
        for d, m in s.items():
            c = Counter(m.values()); print(d, dict(sorted(c.items())))
    json.dump(tabs, open(root / 'results/scores.json', 'w'), indent=1)
