#!/usr/bin/env python3
"""tcl opt (default profile, tcl8.6) over corpus/files.txt on fixed and base; record time, rc, output."""
import os, json, subprocess, sys, time
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
root = Path(__file__).resolve().parent.parent
files = [l.strip() for l in (root / 'corpus' / os.environ.get('CORPUS_LIST','files.txt')).read_text().split('\n') if l.strip()]
BINS = {'fixed': '/home/user/rc/target/debug/tcl', 'base': '/home/user/rc4/target/debug/tcl'}
def run(a):
    label, f = a
    out = root / 'corpus' / (os.environ.get('CORPUS_OUT','') + label)
    out.mkdir(exist_ok=True)
    key = f.replace('/', '__')
    t = time.time()
    try:
        p = subprocess.run([BINS[label], 'opt', '--dialect', 'tcl8.6', f], capture_output=True, timeout=300, cwd='/tmp')
        dt = time.time() - t
        (out / key).write_text(p.stdout.decode(errors='replace'))
        return label, f, {'rc': p.returncode, 'secs': round(dt, 2), 'stderr': p.stderr.decode(errors='replace')[:300]}
    except subprocess.TimeoutExpired:
        return label, f, {'rc': 'TIMEOUT', 'secs': 300}
res = {}
with ThreadPoolExecutor(int(sys.argv[1]) if len(sys.argv) > 1 else 3) as ex:
    for label, f, r in ex.map(run, [(l, f) for f in files for l in BINS]):
        res.setdefault(label, {})[f] = r
(root / 'results' / os.environ.get('CORPUS_JSON','corpus.json')).write_text(json.dumps(res, indent=1))
print('done')
