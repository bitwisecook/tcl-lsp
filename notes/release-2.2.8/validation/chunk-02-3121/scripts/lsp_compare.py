#!/usr/bin/env python3
"""lsp_compare.py BIN DIALECT : compare settled LSP W210 (0-based) with CLI W210 (1-based) for the lspfx subset; prints rows."""
import json, re, sys
from pathlib import Path
root = Path(__file__).resolve().parent.parent
b, d = sys.argv[1:3]
cli = json.load(open(root / f'results/lspfx-cli-{b}.json'))[d]
lsp = {}; pub = {}
for n in ('lspfx', 'lspfxr'):
    p = root / f'results/{n}-lsp-{b}-{d}.json'
    if p.exists():
        j = json.load(open(p))
        for k, v in j['diag'].items():
            if v is not None: lsp[k] = v; pub[k] = j['publish'][k]
nm = lambda x: re.search("'(.*?)'", x['message']).group(1)
rows = []; bad = 0
for s in sorted(cli):
    if s not in lsp: rows.append((s, 'LSP-MISSING')); bad += 1; continue
    a = sorted((x['line'] - 1, x['column'] - 1, nm(x)) for x in cli[s])
    l = sorted((x['line0'], x['col0'], nm(x)) for x in lsp[s])
    rows.append((s, 'agree' if a == l else 'DIFF', a, l))
    bad += a != l
print(f'{b} {d}: {len(rows)} fixtures, {bad} CLI/LSP differences, publish={set(pub.values())}')
for r in rows:
    if r[1] != 'agree': print(r)
json.dump([list(map(str, r)) for r in rows], open(root / f'results/lsp-compare-{b}-{d}.json', 'w'), indent=1)
