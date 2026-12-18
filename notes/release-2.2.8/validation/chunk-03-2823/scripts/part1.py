#!/usr/bin/env python3
"""Part 1: replay chunk 03's receipts through the official tcl_probe.py (CLI diag + settled LSP) + tclsh.
usage: part1.py fixed|base"""
import json, subprocess, sys, pathlib, time
from concurrent.futures import ThreadPoolExecutor
which = sys.argv[1]
RC = {'fixed': '/home/user/rc3', 'base': '/home/user/rc2'}[which]
PROBE = '/home/user/tcl-lsp/.claude/skills/tcl-probe/tcl_probe.py'
REPROS = pathlib.Path('/home/user/audit/notes/release-2.2.8/2823/repros')
OUT = pathlib.Path('/home/user/audit/notes/release-2.2.8/validation/chunk-03-2823/part1')
EXPECT = {'upvar-exact': 1, 'global-exact': 1, 'root-exact': 1, 'direct-taint-control': 1,
          'earlier-read-control': 0, 'unrelated-cell-control': 0, 'clean-overwrite-control': 0}
def run(args):
    r = subprocess.run(['python3', PROBE] + args, capture_output=True, text=True, cwd='/home/user/tcl-lsp')
    return r
def case(job):
    name, rel = job
    f = REPROS / f'{name}.tcl'
    d = f'tcl{rel}'
    t0 = time.time()
    c = run(['diag', str(f), '--tcl-bin', f'{RC}/target/debug/tcl', '--dialect', d, '--json'])
    t1 = time.time()
    l = run(['lsp', 'diagnostics', str(f), '--server-bin', f'{RC}/target/debug/tcl-lsp-server', '--language-id', d, '--settle', '--json'])
    t2 = time.time()
    def parse(r):
        try: return json.loads(r.stdout)
        except Exception: return {'error': r.stdout[-300:] + r.stderr[-300:]}
    cj, lj = parse(c), parse(l)
    def t100_cli(j):
        rows = j.get('rows') or j.get('result', {}).get('rows') or []
        return rows
    o = subprocess.run([f'/root/.local/bin/tclsh{rel}', str(f)], input='puts inbound\n', capture_output=True, text=True)
    return dict(case=name, rel=rel, cli=cj, lsp=lj, cli_rc=c.returncode, lsp_rc=l.returncode, cli_s=t1-t0, lsp_s=t2-t1,
                tclsh_out=o.stdout, tclsh_err=o.stderr, tclsh_rc=o.returncode)
jobs = [(n, r) for n in EXPECT for r in ['8.4', '8.5', '8.6', '9.0', '9.1']]
with ThreadPoolExecutor(3) as ex:
    res = list(ex.map(case, jobs))
json.dump(res, open(OUT / f'raw-{which}.json', 'w'), indent=1)
print('done', len(res))
