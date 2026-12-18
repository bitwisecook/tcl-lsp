import json, os, sys
D = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
bad = 0; n = 0
for b in ('rc', 'rc5'):
    L = json.load(open(f'{D}/raw/p2lsp_{b}_8.6.json'))
    C = json.load(open(f'{D}/raw/p2_{b}_8.6.json'))
    Cb = {os.path.basename(f): ds for f, ds in C.items()}
    for f, ds in L.items():
        name = os.path.basename(f)
        # compare codes + positions (LSP 0-based -> 1-based) 
        lsp = sorted((c, l + 1, ch + 1) for c, l, ch in (ds or []) if c.startswith('W23'))
        cli = sorted((d['code'], d['line'], d['column']) for d in Cb[name] if d['code'].startswith('W23'))
        n += 1
        if lsp != cli:
            bad += 1
            print(b, name, 'LSP-only', sorted(set(lsp) - set(cli)), 'CLI-only', sorted(set(cli) - set(lsp)))
print('compared', n, 'mismatching', bad)
