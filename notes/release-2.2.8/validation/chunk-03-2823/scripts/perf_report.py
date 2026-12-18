import json, statistics, pathlib
import score as S
R = S.ROOT / 'results'
f = json.load(open(R / 'perf-fixed.json')); b = json.load(open(R / 'perf-base.json'))
# idle reference: trivial fixture to estimate startup cost under the same load
rows = []
for n in sorted(f):
    for d in sorted(f[n]):
        if n in b and d in b[n]:
            F, B = f[n][d], b[n][d]
            rows.append((n, d, B['cpu'], F['cpu'], B['wall'], F['wall'], F['err'] or B['err'] or ''))
lines = ['| fixture | dialect | base cpu s | fixed cpu s | base wall s | fixed wall s | fixed/base cpu | flags |', '|---|---|---|---|---|---|---|---|']
for n, d, bc, fc, bw, fw, e in rows:
    flags = []
    if max(fc, bc) > 5: flags.append('cpu>5s')
    if max(fw, bw) > 5: flags.append('wall>5s')
    if e: flags.append(e)
    if fc > 1.5 * bc and fc > 5: flags.append('fixed >1.5x base')
    lines.append(f'| {n} | {d} | {bc} | {fc} | {bw} | {fw} | {fc / bc:.2f} | {", ".join(flags)} |')
open(R / 'perf-table.md', 'w').write('\n'.join(lines) + '\n')
ratios = [fc / bc for n, d, bc, fc, bw, fw, e in rows if bc > 0]
print('rows', len(rows), 'median fixed/base cpu', round(statistics.median(ratios), 2), 'max', round(max(ratios), 2))
print('cpu > 5 s: base', sum(1 for r in rows if r[2] > 5), 'fixed', sum(1 for r in rows if r[3] > 5), '| wall > 5 s: base', sum(1 for r in rows if r[4] > 5), 'fixed', sum(1 for r in rows if r[5] > 5))
print('timeouts/errors', [r for r in rows if r[6]])
for r in sorted(rows, key=lambda r: -r[3])[:8]: print(r)
# scaling: pick families
import re
for fam in ['i-wide-', 'i-wide-global-', 'i-many-aliases-one-cell-', 'i-readers-', 'i-chain-', 'i-branches-', 'i-diamonds-']:
    pts = sorted((int(re.search(r'(\d+)', n[len(fam):]).group(1)), bc, fc) for n, d, bc, fc, *_ in rows if n.startswith(fam) and d == 'tcl8.6' and re.fullmatch(r'\d+(-proc)?', n[len(fam):]))
    print(fam, [(k, b_, f_) for k, b_, f_ in pts])
