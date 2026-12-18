#!/usr/bin/env python3
"""Minimal repros: tclsh 8.4-9.1 output (stdin from repros.json), CLI T-codes on base/fixed for each dialect (1-based line:col)."""
import json, subprocess, pathlib
ROOT = pathlib.Path(__file__).resolve().parent.parent
RP = ROOT / 'repros'
rep = json.load(open(RP / 'repros.json'))
out = {k: dict(tclsh={}, cli={'base': {}, 'fixed': {}}) for k in rep}
for k, v in rep.items():
    for ver in ['8.4', '8.5', '8.6', '9.0', '9.1']:
        p = subprocess.run([f'/root/.local/bin/tclsh{ver}', str(RP / f'{k}.tcl'), v['stdin']], input=v['stdin'] + '\n', capture_output=True, text=True, timeout=30)
        out[k]['tclsh'][ver] = dict(rc=p.returncode, stdout=p.stdout.strip(), stderr=p.stderr.strip().splitlines()[:1])
for b, binp in [('base', '/home/user/rc2/target/debug/tcl'), ('fixed', '/home/user/rc3/target/debug/tcl')]:
    for ver in ['8.4', '8.5', '8.6', '9.0', '9.1']:
        p = subprocess.run([binp, 'diag', '--json', '--dialect', f'tcl{ver}'] + [str(RP / f'{k}.tcl') for k in rep], capture_output=True, text=True)
        for e in json.loads(p.stdout):
            k = pathlib.Path(e['file']).stem
            out[k]['cli'][b][ver] = [f"{x['code']}@{x['line']}:{x['column']}" for x in e['diagnostics'] if x['code'] in ('T100', 'T101', 'T102', 'T104', 'T105')]
json.dump(out, open(ROOT / 'results/repros.json', 'w'), indent=1)
for k, o in out.items():
    print(k)
    print('  tclsh:', {v: (d['stdout'] or d['stderr']) for v, d in o['tclsh'].items()})
    print('  base :', o['cli']['base'])
    print('  fixed:', o['cli']['fixed'])
