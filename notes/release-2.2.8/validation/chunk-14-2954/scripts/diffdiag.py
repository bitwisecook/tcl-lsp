#!/usr/bin/env python3
"""Diff ALL diagnostics base(rc) vs fixed(rc5) for a tag over versions. usage: diffdiag.py TAG VER[,VER..]  (TAG e.g. p2 or corpus_tcllib; files raw/{TAG}_{b}_{v}.json)"""
import json, sys, os, collections
D = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
tag = sys.argv[1]; vers = sys.argv[2].split(',')
tot = collections.Counter(); nfiles = 0; changed = []
for v in vers:
    t = tag.replace('{v}', v)
    a = json.load(open(f'{D}/raw/{t}_rc_{v}.json')); b = json.load(open(f'{D}/raw/{t}_rc5_{v}.json'))
    key = lambda d: (d['code'], d['line'], d['column'], d['severity'], d['message'])
    for f in sorted(set(a) | set(b)):
        nfiles += 1
        ca = collections.Counter(map(key, a.get(f, []))); cb = collections.Counter(map(key, b.get(f, [])))
        for k in (ca - cb): tot['removed ' + k[0]] += 1; changed.append((v, os.path.basename(f), 'removed', k))
        for k in (cb - ca): tot['ADDED ' + k[0]] += 1; changed.append((v, os.path.basename(f), 'ADDED', k))
print(tag, vers, 'files', nfiles, dict(tot))
out = f'{D}/raw/diffdiag_{tag.replace("{v}","V")}.tsv'
with open(out, 'w') as fh:
    for c in changed: fh.write('\t'.join(map(str, c)) + '\n')
