#!/usr/bin/env python3
"""corpus.py BIN_NAME LISTFILE [DIALECT]: one `tcl diag --json` per file, W210 only, per-file wall time, 60s cap.
Writes results/corpus-<BIN_NAME>.json = {file: {'t': secs, 'w210': [[line,col,msg]], 'timeout': bool}}"""
import json, subprocess, sys, time
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
root = Path(__file__).resolve().parent.parent
BINS = {'fixed': '/home/user/rc2/target/debug/tcl', 'base': '/home/user/rc/target/debug/tcl',
        'base0': '/tmp/claude-0/s/252694261972/scratchpad/keep/base0/tcl'}
b, lst = sys.argv[1:3]; dialect = sys.argv[3] if len(sys.argv) > 3 else 'tcl8.6'
files = [l.strip() for l in open(lst) if l.strip()]
def one(f):
    t = time.perf_counter()
    try:
        p = subprocess.run([BINS[b], 'diag', '--dialect', dialect, '--json', f], capture_output=True, timeout=60)
        dt = time.perf_counter() - t
        try:
            d = json.loads(p.stdout)
            w = [[x['line'], x['column'], x['message']] for e in d for x in e['diagnostics'] if x['code'] == 'W210']
        except Exception as e:
            return f, {'t': dt, 'w210': [], 'error': f'rc={p.returncode} {e}'}
        return f, {'t': dt, 'w210': w}
    except subprocess.TimeoutExpired:
        return f, {'t': 60.0, 'w210': [], 'timeout': True}
out = {}
with ThreadPoolExecutor(2) as ex:
    for f, r in ex.map(one, files): out[f] = r
tag = sys.argv[4] if len(sys.argv) > 4 else ''
(root / 'results' / f'corpus{tag}-{b}.json').write_text(json.dumps(out, indent=0, sort_keys=True))
print(b, len(out), sum(len(v['w210']) for v in out.values()), 'max', max(v['t'] for v in out.values()))
