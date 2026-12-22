"""Replay merged.tsv (2733) and the c93 follow-up repros on fresh binaries. usage: replay2733.py BIN OUT"""
import csv, json, pathlib, subprocess, sys, tempfile, shutil
N = pathlib.Path('/home/user/audit/notes/release-2.2.8/2733'); P = '/home/user/tcl-lsp/.claude/skills/tcl-probe/tcl_probe.py'
B = pathlib.Path(sys.argv[1])
def run(*a):
    p = subprocess.run([sys.executable, P, *map(str, a), '--require-fresh', '--json'], capture_output=True, text=True)
    if p.returncode not in (0, 1) or not p.stdout.strip(): raise SystemExit(f'{a}: {p.returncode} {p.stderr[-400:]}')
    return json.loads(p.stdout)
def fmt(ds, k): return ', '.join(f"{d['code']}@{d['line'+k]}:{d['col'+k]}" for d in ds if d.get('line'+k) is not None and not d.get('suppressed'))
def probe(f, prof, line, col):
    with tempfile.TemporaryDirectory() as t:
        g = pathlib.Path(t, f.name); shutil.copy(f, g)
        l = ('--server-bin', B/'tcl-lsp-server', '--language-id', prof)
        items = run('lsp', 'completion', g, line, col, *l)['result']
        items = items.get('items', items) if isinstance(items, dict) else items
        lsp = run('lsp', 'diagnostics', g, *l, '--settle')['result']['diagnostics']
        cli = run('diag', g, '--tcl-bin', B/'tcl', '--dialect', prof, '--show-suppressed')['diagnostics']
    return items, fmt(cli, '1'), fmt(lsp, '0')
bad = n = 0
with open(sys.argv[2], 'w') as o:
    print('case\tprofile\tposition0\titems\tcli1\tlsp0\tverdict', file=o)
    for r in csv.reader(open(N/'merged.tsv'), delimiter='\t'):
        if r[0] == 'case': continue
        r += [''] * (6 - len(r)); case, prof, pos, want, wcli, wlsp = r[:6]
        items, cli, lsp = probe(next((N/'repros').glob(case + '.*')), prof, *pos.split(':'))
        labels = [w.split(' (')[0] for w in want.split('), ')] if want else []
        got = {i['label']: i.get('detail') for i in items}
        gs = ', '.join(f'{l} ({got[l]})' for l in labels if l in got)
        ok = gs == want if want else got.get('length') != 'Return number of characters.'
        ok = ok and sorted(cli.split(', ')) == sorted(wcli.split(', ')) and sorted(lsp.split(', ')) == sorted(wlsp.split(', '))
        n += 1; bad += not ok
        print(case, prof, pos, gs, cli, lsp, 'ok' if ok else f'BAD want {want}|{wcli}|{wlsp}', sep='\t', file=o)
    for f in sorted((N/'c93-follow-up').glob('*.tcl')):
        text = f.read_text(); at = text.index('string le') + 9
        line = text.count('\n', 0, at); col = at - (text.rfind('\n', 0, at) + 1)
        for prof in ('tcl8.4', 'tcl8.5', 'tcl8.6', 'tcl9.0', 'tcl9.1'):
            items, cli, lsp = probe(f, prof, line, col)
            d = {i['label']: i.get('detail') for i in items}.get('length'); ok = d == 'Return number of characters.'
            n += 1; bad += not ok
            print(f.stem, prof, f'{line}:{col}', f'length ({d})', cli, lsp, 'ok' if ok else 'BAD', sep='\t', file=o)
print(n, 'cases', bad, 'bad')
