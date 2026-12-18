#!/usr/bin/env python3
"""Run every fixture under tclsh8.4..9.1; decide real data-flow truth (MARK printed => tainted value reached the sink)."""
import json, subprocess, pathlib, os, sys
from concurrent.futures import ThreadPoolExecutor
ROOT = pathlib.Path(__file__).resolve().parent.parent
FX = ROOT / 'fixtures'
man = json.load(open(FX / 'manifest.json'))
VERS = ['8.4', '8.5', '8.6', '9.0', '9.1']
def one(args):
    m, v = args
    if m['static_only']:
        return m['name'], v, None
    runs = m['runs'] or [{}]
    res = []
    for r in runs:
        env = dict(os.environ)
        env.update({'BR': '0', 'BR0': '0', 'BR1': '0', 'BR2': '0', 'FOO': m['payload']})
        env.update(r)
        stdin = (m['payload'] + '\n') * m['payload_lines']
        try:
            p = subprocess.run([f'/root/.local/bin/tclsh{v}', str(FX / f"{m['name']}.tcl"), m['payload']], input=stdin,
                               capture_output=True, text=True, env=env, timeout=20, cwd=str(FX))
            res.append(dict(rc=p.returncode, out=p.stdout[-300:], err=p.stderr[-300:], mark='MARK' in p.stdout.split()))
        except subprocess.TimeoutExpired:
            res.append(dict(rc=-9, out='', err='timeout', mark=False))
    truth = any(x['mark'] for x in res)
    valid = truth or all(x['rc'] == 0 for x in res)
    return m['name'], v, dict(truth=truth, valid=valid, runs=res)
jobs = [(m, v) for m in man for v in VERS]
out = {}
with ThreadPoolExecutor(3) as ex:
    for n, v, r in ex.map(one, jobs):
        out.setdefault(n, {})[v] = r
json.dump(out, open(ROOT / 'results' / 'oracle.json', 'w'), indent=1)
bad = [(n, v, d['runs'][0]['err'][:100]) for n, vv in out.items() for v, d in vv.items() if d and not d['valid']]
print(len(bad), 'invalid (fixture, version) pairs')
import collections
c = collections.Counter(n for n, v, e in bad)
for n, k in sorted(c.items()):
    mm = next(m for m in man if m['name'] == n)
    print(n, k, 'minver', mm['minver'], [e for nn, v, e in bad if nn == n][:1])
