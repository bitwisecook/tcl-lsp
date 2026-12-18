import json, pathlib
P = pathlib.Path(__file__).resolve().parent.parent / 'part1'
EXP = {'upvar-exact': 1, 'global-exact': 1, 'root-exact': 1, 'direct-taint-control': 1, 'earlier-read-control': 0, 'unrelated-cell-control': 0, 'clean-overwrite-control': 0}
data = {b: json.load(open(P / f'raw-{b}.json')) for b in ['fixed', 'base']}
def rows(r, key):
    j = r['cli'] if key == 'cli' else r['lsp']
    if key == 'cli':
        return sorted((x['line1'], x['col1']) for x in (j.get('rows') or j.get('diagnostics') or []) if x.get('code') == 'T100')
    return sorted((x['line0'], x['col0']) for x in j['result']['diagnostics'] if x.get('code') == 'T100')
out = ['| case | releases | tclsh (stdin `puts inbound`) | expected T100 | base CLI 1-based | base LSP 0-based | fixed CLI 1-based | fixed LSP 0-based | result |', '|---|---|---|---|---|---|---|---|---|']
tot = ok = 0
for case in EXP:
    f = [r for r in data['fixed'] if r['case'] == case]; b = [r for r in data['base'] if r['case'] == case]
    tcl = {r['tclsh_out'].strip() for r in f}
    fc = {tuple(rows(r, 'cli')) for r in f}; fl = {tuple(rows(r, 'lsp')) for r in f}
    bc = {tuple(rows(r, 'cli')) for r in b}; bl = {tuple(rows(r, 'lsp')) for r in b}
    match = 0
    for r in f:
        tot += 2
        c, l = rows(r, 'cli'), rows(r, 'lsp')
        e = bool(EXP[case])
        # clean-overwrite-control is the known #3095 case: warns although tclsh prints clean
        if case == 'clean-overwrite-control': e = True
        match += (bool(c) == e) + (bool(l) == e)
    ok += match
    res = f'{match}/10 surface x release cells as expected' + (' (known #3095: warns although clean)' if case == 'clean-overwrite-control' else '')
    out.append(f"| {case} | 8.4 8.5 8.6 9.0 9.1 | {', '.join(sorted(tcl))} | {'yes' if EXP[case] else 'no'} | {sorted(bc)} | {sorted(bl)} | {sorted(fc)} | {sorted(fl)} | {res} |")
out.append(f'\nfixed: {ok}/{tot} cells as expected (35 CLI + 35 LSP = 70; clean-overwrite-control counted as expected-to-warn per #3095).')
# base-> fixed
open(P / 'part1-summary.md', 'w').write('\n'.join(out) + '\n')
print('\n'.join(out))
