import json, sys
which = sys.argv[1]
R = json.load(open(f'/home/user/audit/notes/release-2.2.8/validation/chunk-03-2823/part1/raw-{which}.json'))
EXP = {'upvar-exact': 1, 'global-exact': 1, 'root-exact': 1, 'direct-taint-control': 1, 'earlier-read-control': 0, 'unrelated-cell-control': 0, 'clean-overwrite-control': 0}
print('case | rel | CLI T100 (1-based line:col) | LSP T100 (0-based line:col) | tclsh | expect(T100) | match | CLI s | LSP s')
mm = 0
for r in R:
    c = r['cli'].get('result', r['cli']); l = r['lsp'].get('result', r['lsp'])
    def t100(j):
        rows = j.get('rows') or j.get('diagnostics') or []
        return rows
    crow = [(x.get('line1'), x.get('col1')) for x in (c.get('rows') or c.get('diagnostics') or []) if x.get('code') == 'T100']
    lrow = [(x.get('line0'), x.get('col0')) for x in (l.get('diagnostics') or []) if x.get('code') == 'T100']
    ok = (bool(crow) == bool(lrow))
    print(f"{r['case']} | {r['rel']} | {crow} | {lrow} | {r['tclsh_out'].strip()!r} rc={r['tclsh_rc']} | {EXP[r['case']]} | {'cli==lsp' if ok else 'CLI/LSP DIFFER'} | {r['cli_s']:.1f} | {r['lsp_s']:.1f}")
