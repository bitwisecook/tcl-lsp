#!/usr/bin/env python3
"""Run every fixture under tclsh 8.4-9.1 (stdin=/dev/null); write results/oracle.json."""
import json, re, subprocess, sys
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
root = Path(__file__).resolve().parent.parent
fx = root / 'fx'
VERS = ['8.4', '8.5', '8.6', '9.0', '9.1']
rx = re.compile(r'can\'t read "([^"(]+)(?:\(([^"]*)\))?": (no such variable|no such element in array|variable isn\'t array)')
def run(args):
    f, v = args
    try:
        p = subprocess.run([str(Path.home() / f'.local/bin/tclsh{v}'), str(f)], stdin=subprocess.DEVNULL,
                           capture_output=True, timeout=10, cwd=str(fx))
    except subprocess.TimeoutExpired:
        return f.stem, v, {'kind': 'TIMEOUT'}
    err = p.stderr.decode(errors='replace'); first = err.split('\n', 1)[0]
    if p.returncode == 0:
        return f.stem, v, {'kind': 'OK', 'stdout': p.stdout.decode(errors='replace')[:200]}
    m = rx.match(first)
    if m:
        return f.stem, v, {'kind': 'FAIL', 'var': m.group(1), 'msg': first}
    return f.stem, v, {'kind': 'ERR', 'msg': first[:200]}
jobs = [(f, v) for f in sorted(fx.glob('*.tcl')) for v in VERS]
res = {}
with ThreadPoolExecutor(4) as ex:
    for stem, v, r in ex.map(run, jobs):
        res.setdefault(stem, {})[v] = r
(root / 'results').mkdir(exist_ok=True)
(root / 'results' / 'oracle.json').write_text(json.dumps(res, indent=1, sort_keys=True))
from collections import Counter
print(Counter(r['kind'] for d in res.values() for r in d.values()))
