#!/usr/bin/env python3
"""Batched CLI run (startup of the debug binary costs ~2 s CPU, so one invocation covers many files).
usage: run_cli_batch.py fixed|base [BATCH]   -> results/cli-<which>.json  {name:{dialect:{diags,secs(batch-share),rc,err}}}
Cross-file contamination is ruled out separately (run_cli_single.py on a sample gives identical diagnostics)."""
import json, subprocess, sys, time, pathlib, os
from concurrent.futures import ThreadPoolExecutor
which = sys.argv[1]
BATCH = int(sys.argv[2]) if len(sys.argv) > 2 else 40
import fnmatch
PAT = sys.argv[3] if len(sys.argv) > 3 else '*'
ROOT = pathlib.Path(__file__).resolve().parent.parent
BIN = {'fixed': '/home/user/rc3/target/debug/tcl', 'base': '/home/user/rc2/target/debug/tcl'}[which]
man = json.load(open(ROOT / 'fixtures/manifest.json'))
DIALECTS = ['tcl8.4', 'tcl8.5', 'tcl8.6', 'tcl9.0', 'tcl9.1']
FX = ROOT / 'fixtures'
jobs = []
for d in DIALECTS + ['f5-irules']:
    names = [m['name'] for m in man if (m['dialect'] == d if d == 'f5-irules' else m['dialect'] is None)]
    # keep the perf fixtures out of the batch: they are timed one by one
    names = [n for n in names if not n.startswith('i-') and fnmatch.fnmatch(n, PAT)]
    for i in range(0, len(names), BATCH):
        jobs.append((d, names[i:i + BATCH]))
def run(job):
    d, names = job
    t0 = time.time()
    try:
        p = subprocess.run([BIN, 'diag', '--json', '--dialect', d] + [str(FX / f'{n}.tcl') for n in names], capture_output=True, text=True, timeout=1800)
        j = json.loads(p.stdout)
        got = {pathlib.Path(e['file']).stem: [[x['line'], x['column'], x['code'], x['message'][:100] if x['code'].startswith(('T', 'IRULE')) else ''] for x in e['diagnostics']] for e in j}
        return d, names, got, None, round(time.time() - t0, 1)
    except Exception as e:
        return d, names, {}, f'{type(e).__name__}: {e}', round(time.time() - t0, 1)
out = {}
with ThreadPoolExecutor(2) as ex:
    for d, names, got, err, dt in ex.map(run, jobs):
        for n in names:
            if n in got: out.setdefault(n, {})[d] = dict(diags=got[n], secs=None, rc=None, err=None)
            else: out.setdefault(n, {})[d] = dict(diags=[], secs=None, rc=None, err=err or 'missing from output')
        print(which, d, len(names), 'files', dt, 's', 'ERR ' + err if err else '', flush=True)
json.dump(out, open(ROOT / 'results' / (f'cli-{which}.json' if PAT == '*' else f'cli-{which}-{PAT.strip(chr(42)).strip(chr(45))}.json'), 'w'))
