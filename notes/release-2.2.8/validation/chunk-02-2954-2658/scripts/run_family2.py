#!/usr/bin/env python3
import json, subprocess, sys, re
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
root = Path(__file__).resolve().parent.parent
BINS = {'base0': '/tmp/claude-0/s/252694261972/scratchpad/base0/target/debug/tcl', 'base1': '/tmp/claude-0/s/252694261972/scratchpad/base1/target/debug/tcl', 'fixed': '/home/user/rc/target/debug/tcl'}
files = sorted((root / 'fx2').glob('*.tcl'))
def tclsh(v, f):
    p = subprocess.run([str(Path.home() / f'.local/bin/tclsh{v}'), str(f)], stdin=subprocess.DEVNULL, capture_output=True, timeout=10, cwd=str(f.parent))
    if p.returncode == 0: return 'OK'
    m = re.match(r'can\'t read "([^"(]*)', p.stderr.decode().split('\n')[0])
    return f'FAIL({m.group(1)})' if m else 'ERR'
def diag(b):
    p = subprocess.run([BINS[b], 'diag', '--dialect', 'tcl8.6', '--json'] + [str(f) for f in files], capture_output=True)
    return {Path(e['file']).stem: sorted(re.search("'(.*?)'", x['message']).group(1) for x in e['diagnostics'] if x['code'] == 'W210') for e in json.loads(p.stdout)}
with ThreadPoolExecutor(3) as ex:
    futs = {b: ex.submit(diag, b) for b in BINS}
    ora = {f.stem: {v: tclsh(v, f) for v in ('8.6', '9.1')} for f in files}
    res = {b: fu.result() for b, fu in futs.items()}
json.dump({'oracle': ora, 'diag': res}, open(root / 'results/family2.json', 'w'), indent=1, sort_keys=True)
print('done')
