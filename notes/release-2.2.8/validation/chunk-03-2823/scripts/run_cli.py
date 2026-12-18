#!/usr/bin/env python3
"""CLI differential: tcl diag --json per fixture x dialect x binary.  usage: run_cli.py fixed|base [name-glob]"""
import json, subprocess, sys, time, pathlib, fnmatch
from concurrent.futures import ThreadPoolExecutor
which = sys.argv[1]
pat = sys.argv[2] if len(sys.argv) > 2 else '*'
ROOT = pathlib.Path(__file__).resolve().parent.parent
BIN = {'fixed': '/home/user/rc3/target/debug/tcl', 'base': '/home/user/rc2/target/debug/tcl'}[which]
man = [m for m in json.load(open(ROOT / 'fixtures/manifest.json')) if fnmatch.fnmatch(m['name'], pat)]
DIALECTS = ['tcl8.4', 'tcl8.5', 'tcl8.6', 'tcl9.0', 'tcl9.1']
def run(job):
    m, d = job
    f = ROOT / 'fixtures' / f"{m['name']}.tcl"
    t0 = time.time()
    try:
        p = subprocess.run([BIN, 'diag', '--dialect', d, '--json', str(f)], capture_output=True, text=True, timeout=120)
        dt = time.time() - t0
        try:
            j = json.loads(p.stdout)
            diags = [[x['line'], x['column'], x['code'], x['message'][:100] if x['code'].startswith(('T', 'IRULE')) else ''] for e in j for x in e['diagnostics']]
            err = None
        except Exception as e:
            diags, err = [], f'parse: {e}: {p.stdout[:200]} {p.stderr[:200]}'
        return m['name'], d, dict(secs=round(dt, 3), rc=p.returncode, diags=diags, err=err)
    except subprocess.TimeoutExpired:
        return m['name'], d, dict(secs=120, rc=-9, diags=[], err='timeout')
jobs = []
for m in man:
    for d in ([m['dialect']] if m['dialect'] else DIALECTS):
        jobs.append((m, d))
import os
rp = ROOT / 'results' / f'cli-{which}.json'
out = json.load(open(rp)) if (rp.exists() and pat != '*') else {}
if len(sys.argv) > 3 and sys.argv[3] == 'errs':
    out = json.load(open(rp)); man = [m for m in man if any(r['err'] for r in out.get(m['name'], {}).values()) or m['name'] not in out]
    jobs = [(m, d) for m in man for d in ([m['dialect']] if m['dialect'] else DIALECTS)]
with ThreadPoolExecutor(3) as ex:
    for n, d, r in ex.map(run, jobs):
        out.setdefault(n, {})[d] = r
json.dump(out, open(ROOT / 'results' / f'cli-{which}.json', 'w'))
print(which, len(jobs), 'runs; errors:', sum(1 for v in out.values() for r in v.values() if r['err']), 'max secs', max(r['secs'] for v in out.values() for r in v.values()))
