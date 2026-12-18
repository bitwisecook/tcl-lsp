#!/usr/bin/env python3
"""Tables and base-vs-fixed diff from results/cli-*.json, lsp-*.json, oracle.json.  Writes results/tables.md and results/changes.tsv"""
import json, pathlib, collections
import score as S
ROOT = S.ROOT; man = S.man
fx, bs = S.load_cli('fixed'), S.load_cli('base')
sc = {'fixed': S.score(fx, True), 'base': S.score(bs, True)}
D = S.DIALECTS
lines = []
def tally(scores, dialect=None, names=None):
    c = collections.Counter()
    for n, per in scores.items():
        if names is not None and n not in names: continue
        for d, r in per.items():
            if dialect and d != dialect: continue
            c[r['o']] += 1
    return c
# ---- overall CLI table
lines.append('## CLI totals (T100/T105 at the sink line; truth = tclsh per release)\n')
lines.append('| binary | dialect | TP | FN | TN | FP | N/A | ERR |\n|---|---|---|---|---|---|---|---|')
for b in ['base', 'fixed']:
    for d in D:
        c = tally(sc[b], d)
        lines.append(f"| {b} | {d} | {c['TP']} | {c['FN']} | {c['TN']} | {c['FP']} | {c['NA']} | {c['ERR']} |")
    c = tally(sc[b])
    lines.append(f"| **{b}** | **all** | {c['TP']} | {c['FN']} | {c['TN']} | {c['FP']} | {c['NA']} | {c['ERR']} |")
# ---- per category
cats = sorted({m['cat'] for m in man.values() if not m['static_only']})
lines.append('\n## CLI by fixture category (all five dialects)\n')
lines.append('| category | fixtures | base TP/FN/TN/FP | fixed TP/FN/TN/FP |\n|---|---|---|---|')
for cat in cats:
    names = {n for n, m in man.items() if m['cat'] == cat}
    cb, cf = tally(sc['base'], None, names), tally(sc['fixed'], None, names)
    lines.append(f"| {cat} | {len(names)} | {cb['TP']}/{cb['FN']}/{cb['TN']}/{cb['FP']} | {cf['TP']}/{cf['FN']}/{cf['TN']}/{cf['FP']} |")
# ---- change list (per fixture, per dialect)
chg = []
for n, per in sc['fixed'].items():
    for d, r in per.items():
        b = sc['base'].get(n, {}).get(d)
        if not b: continue
        if b['warn'] != r['warn'] or b['stray'] != r['stray'] if 'warn' in r and 'warn' in b else False:
            t = S.truth(n, d)
            if t is None: v = 'neutral (no oracle truth)'
            elif b['warn'] != r['warn']:
                v = 'improvement' if (r['warn'] == t) else 'regression'
            else: v = 'neutral (stray T changed)'
            chg.append((n, d, b['o'], r['o'], v, b['stray'], r['stray']))
with open(ROOT / 'results/changes.tsv', 'w') as f:
    f.write('fixture\tdialect\tbase\tfixed\tverdict\tbase_stray\tfixed_stray\n')
    for c in sorted(chg): f.write('\t'.join(map(str, c)) + '\n')
byf = collections.defaultdict(list)
for c in chg: byf[c[0]].append(c)
lines.append(f'\n## Changed between base and fixed: {len(byf)} fixtures ({len(chg)} fixture x dialect cells)\n')
cnt = collections.Counter(c[4] for c in chg)
lines.append('verdict counts (cells): ' + ', '.join(f'{k}={v}' for k, v in sorted(cnt.items())) + '\n')
lines.append('| fixture | dialects | base -> fixed | verdict |\n|---|---|---|---|')
for n, cs in sorted(byf.items()):
    ds = ','.join(c[1][3:] for c in cs)
    tr = sorted({f'{c[2]}->{c[3]}' for c in cs})
    vs = sorted({c[4] for c in cs})
    lines.append(f"| {n} | {ds} | {'; '.join(tr)} | {'; '.join(vs)} |")
# ---- remaining wrong on fixed (FN/FP)
lines.append('\n## Fixed: every FN / FP cell\n')
lines.append('| fixture | known | FN dialects | FP dialects | base FN/FP same? |\n|---|---|---|---|---|')
for n, per in sorted(sc['fixed'].items()):
    fn = [d[3:] for d, r in per.items() if r['o'] == 'FN']; fp = [d[3:] for d, r in per.items() if r['o'] == 'FP']
    if not fn and not fp: continue
    bper = sc['base'].get(n, {})
    same = all(bper.get('tcl' + d, {}).get('o') == per['tcl' + d]['o'] for d in fn + fp)
    lines.append(f"| {n} | {man[n]['known'] or ''} | {','.join(fn)} | {','.join(fp)} | {'same on base' if same else 'DIFFERS from base'} |")
# ---- stray T100s
lines.append('\n## Stray T100/T105 (on a line other than the sink line), fixed vs base\n')
sf = sum(r['stray'] for per in sc['fixed'].values() for r in per.values() if 'stray' in r)
sb = sum(r['stray'] for per in sc['base'].values() for r in per.values() if 'stray' in r)
lines.append(f'cells with stray T: base {sb}, fixed {sf}\n')
open(ROOT / 'results/tables.md', 'w').write('\n'.join(lines))
print('\n'.join(lines[:60]))
