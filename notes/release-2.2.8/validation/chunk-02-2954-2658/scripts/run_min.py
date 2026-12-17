#!/usr/bin/env python3
import subprocess, sys, json, re
from pathlib import Path
root = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(Path(__file__).parent))
from min_cases import M
BINS = {'base0': '/tmp/claude-0/s/252694261972/scratchpad/base0/target/debug/tcl',
        'base1': '/tmp/claude-0/s/252694261972/scratchpad/base1/target/debug/tcl',
        'fixed': '/home/user/rc/target/debug/tcl'}
rows = []
(root / 'fx/min').mkdir(parents=True, exist_ok=True)
def tcl(v, f):
    p = subprocess.run([str(Path.home() / f'.local/bin/tclsh{v}'), str(f)], stdin=subprocess.DEVNULL, capture_output=True, timeout=10, cwd=str(f.parent))
    if p.returncode == 0: return 'OK'
    m = re.match(r'can\'t read "([^"]*)"', p.stderr.decode().split('\n')[0])
    return f'FAIL({m.group(1)})' if m else 'ERR:' + p.stderr.decode().split('\n')[0][:40]
def diag(b, d, f):
    p = subprocess.run([BINS[b], 'diag', '--dialect', d, '--json', str(f)], capture_output=True)
    j = json.loads(p.stdout)[0]['diagnostics']
    return ','.join(f"{x['line']}:{x['column']}'{re.search(chr(39)+'(.*?)'+chr(39), x['message']).group(1)}'" for x in j if x['code'] == 'W210') or '-'
print('| id | tclsh8.6 | tclsh9.1 | base0 8.6 | base1 8.6 | fixed 8.6 | fixed 9.1 | note |'); print('|---|---|---|---|---|---|---|---|')
only = sys.argv[1:]
for k, (src, note) in M.items():
    if only and not any(k.startswith(o) for o in only): continue
    f = root / 'fx/min' / f'{k}.tcl'; f.write_text(src)
    print(f"| {k} | {tcl('8.6', f)} | {tcl('9.1', f)} | {diag('base0','tcl8.6',f)} | {diag('base1','tcl8.6',f)} | {diag('fixed','tcl8.6',f)} | {diag('fixed','tcl9.1',f)} | {note} |", flush=True)
