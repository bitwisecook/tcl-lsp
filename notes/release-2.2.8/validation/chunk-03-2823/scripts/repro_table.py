import json, pathlib
R = pathlib.Path('..').resolve() / 'results' if False else pathlib.Path(__file__).resolve().parent.parent / 'results'
rep = json.load(open(R / 'repros.json'))
meta = json.load(open(R.parent / 'repros/repros.json'))
L = {}
for b in ['fixed', 'base']:
    for lang in ['tcl8.6', 'tcl9.0']:
        try: L[(b, lang)] = json.load(open(R / f'lsp3-{b}-{lang}.json'))
        except Exception: L[(b, lang)] = {}
def lsp(b, lang, n):
    r = L[(b, lang)].get(n + '.tcl') or L[(b, lang)].get(n)
    if not r or not r.get('ok'): return 'n/a'
    t = [f"{x[2]}@{x[0]}:{x[1]}" for x in r['diags'] if x[2] in ('T100', 'T101', 'T102', 'T104', 'T105')]
    return ','.join(t) or '-'
def cli(b, v, n):
    return ','.join(rep[n]['cli'][b].get(v, [])) or '-'
def tcl(n):
    d = rep[n]['tclsh']; vals = {v: (x['stdout'] or ('ERR: ' + (x['stderr'][0][:30] if x['stderr'] else ''))) for v, x in d.items()}
    return vals
lines = ['| repro | what | tclsh 8.4 / 8.5 / 8.6 / 9.0 / 9.1 | CLI base (8.6) 1-based | CLI fixed (8.6) 1-based | CLI fixed (9.0) | LSP base 8.6 (0-based) | LSP fixed 8.6 | LSP fixed 9.0 |', '|---|---|---|---|---|---|---|---|---|']
for n in rep:
    t = tcl(n)
    ts = ' / '.join(t[v] for v in ['8.4', '8.5', '8.6', '9.0', '9.1'])
    lines.append(f"| {n} | {meta[n]['note']} | {ts} | {cli('base','8.6',n)} | {cli('fixed','8.6',n)} | {cli('fixed','9.0',n)} | {lsp('base','tcl8.6',n)} | {lsp('fixed','tcl8.6',n)} | {lsp('fixed','tcl9.0',n)} |")
open(R / 'repro-table.md', 'w').write('\n'.join(lines) + '\n')
print('\n'.join(lines))
