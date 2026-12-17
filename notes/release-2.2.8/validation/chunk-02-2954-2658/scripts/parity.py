#!/usr/bin/env python3
import json, sys, re
from pathlib import Path
root = Path(__file__).resolve().parent.parent
d = sys.argv[1]
cli = json.load(open(root / 'results/cli-fixed.json'))[d]
lsp = json.load(open(root / f'results/lsp-{d}.json'))
diff = []; n = 0
for stem, rows in lsp['diag'].items():
    if rows is None: diff.append((stem, 'LSP-FAILED')); continue
    a = sorted((x['line'] - 1, x['column'] - 1, re.search("'(.*?)'", x['message']).group(1)) for x in cli[stem])
    b = sorted((x['line0'], x['col0'], re.search("'(.*?)'", x['message']).group(1)) for x in rows)
    n += 1
    if a != b: diff.append((stem, a, b))
print(d, 'compared', n, 'differences', len(diff), 'publish', {v for v in lsp['publish'].values()})
for x in diff[:30]: print(x)
