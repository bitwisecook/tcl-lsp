#!/usr/bin/env python3
"""Corpus differential.  usage: corpus.py fixed|base
Files: results/corpus-files-filtered.txt.  Derivation: every .tcl under tcllib-2.0 and the Tcl/Tk 8.4..9.1 library directories
(results/corpus-files.txt, 1561 files) that is <= 30 KB and mentions upvar/global AND a taint-source word (gets/read/argv/exec/
socket/chan gets|read/clipboard/env(/HTTP::) = 202 files (corpus-files-all-202.txt); every second one is run (101) because the
host was heavily oversubscribed.  A taint warning cannot differ in a file that has no source.  Third-party sources are listed
by path only.  5 files per tcl diag invocation, 4 invocations at a time, all diagnostics kept."""
import json, subprocess, sys, pathlib, time
from concurrent.futures import ThreadPoolExecutor
which = sys.argv[1]
SUF = sys.argv[2] if len(sys.argv) > 2 else ''
BIN = {'fixed': '/home/user/rc3/target/debug/tcl', 'base': '/home/user/rc2/target/debug/tcl'}[which]
ROOT = pathlib.Path(__file__).resolve().parent.parent
files = [l.rstrip('\n').split('\t') for l in open(ROOT / f'results/corpus-files-filtered{SUF}.txt') if l.strip()]
jobs = []
for dd in sorted({d for d, _ in files}):
    fl = [x for x in files if x[0] == dd]
    jobs += [fl[i:i + 5] for i in range(0, len(fl), 5)]
out = {}
def run(job):
    d = job[0][0]
    fs = [f for _, f in job]
    t0 = time.time()
    try:
        p = subprocess.run([BIN, 'diag', '--json', '--dialect', d] + fs, capture_output=True, text=True, timeout=900)
        j = json.loads(p.stdout)
        got = {e['file']: [[x['line'], x['column'], x['code'], x['message'][:140]] for x in e['diagnostics']] for e in j}
        return {f: dict(diags=got.get(f, []), err=None if f in got else 'missing', dialect=d) for f in fs}, round(time.time() - t0, 1)
    except Exception as e:
        return {f: dict(diags=[], err=f'{type(e).__name__}', dialect=d) for f in fs}, round(time.time() - t0, 1)
n = 0
with ThreadPoolExecutor(4) as ex:
    for res, dt in ex.map(run, jobs):
        out.update(res); n += 1
        print(which, n, '/', len(jobs), dt, 's', flush=True)
json.dump(out, open(ROOT / 'results' / f'corpus{SUF}-{which}.json', 'w'))
print(which, 'done', len(out), 'errors', sum(1 for v in out.values() if v['err']))
