import json, collections
import score as S
man = S.man
cli = {b: S.score(S.load_cli(b), True) for b in ['fixed', 'base']}
out = []
for lang in ['tcl8.6', 'tcl9.0']:
    res = {}
    for b in ['fixed', 'base']:
        L = S.load(f'lsp-{b}-{lang}.json')
        bad = [n for n, r in L.items() if not r.get('ok')]
        res[b] = {n: (S.outcome(S.truth(n, lang), S.warn_of(n, r['diags'], False)[0]), S.warn_of(n, r['diags'], False)[0]) for n, r in L.items() if r.get('ok')}
        c = collections.Counter(o for o, w in res[b].values())
        out.append(f"| LSP {lang} | {b} | {len(L)} | {c['TP']} | {c['FN']} | {c['TN']} | {c['FP']} | {c['NA']} | {len(bad)} |")
    # parity LSP vs CLI (same binary, same dialect)
    par = []
    for b in ['fixed', 'base']:
        for n, (o, w) in res[b].items():
            cw = cli[b].get(n, {}).get(lang, {}).get('warn')
            if cw is not None and cw != w: par.append((b, lang, n, 'cli', cw, 'lsp', w))
    out.append(f'\nCLI vs LSP warn mismatches ({lang}): {len(par)}')
    for p in par: out.append('  ' + ' '.join(map(str, p)))
    ch = [(n, res['base'][n][0], res['fixed'][n][0]) for n in res['fixed'] if n in res['base'] and res['fixed'][n][1] != res['base'][n][1]]
    out.append(f'\nLSP {lang}: fixtures whose result changed base->fixed: {len(ch)}; regressions: ' + str([c for c in ch if c[2] == 'FP' or (c[1] == 'TP' and c[2] == 'FN')]))
hdr = '| surface | binary | fixtures | TP | FN | TN | FP | N/A | LSP errors |\n|---|---|---|---|---|---|---|---|---|\n'
txt = hdr + '\n'.join(l for l in out if l.startswith('| LSP')) + '\n' + '\n'.join(l for l in out if not l.startswith('| LSP'))
open(S.ROOT / 'results/lsp-tables.md', 'w').write(txt)
print(txt)
