#!/usr/bin/env python3
"""min_table.py : for every min/*.tcl run tclsh 8.4..9.1 (stdin /dev/null) and `tcl diag --dialect tcl8.6/tcl8.4/tcl9.1 --json` on fixed/base/base0;
writes min/TABLE.md. CLI positions 1-based line:col."""
import json, os, subprocess, sys
from pathlib import Path
root = Path(__file__).resolve().parent.parent
mind = root / 'min'
files = sorted(mind.glob('*.tcl'))
BINS = {'fixed': '/home/user/rc2/target/debug/tcl', 'base': '/home/user/rc/target/debug/tcl', 'base0': '/tmp/claude-0/s/252694261972/scratchpad/keep/base0/tcl'}
DIAL = sys.argv[1:] or ['tcl8.6']
cli = {}
from concurrent.futures import ThreadPoolExecutor
def run(bd):
    b, d = bd
    r = subprocess.run([BINS[b], 'diag', '--dialect', d, '--json'] + [str(f) for f in files], capture_output=True)
    return b, d, json.loads(r.stdout)
with ThreadPoolExecutor(9) as ex:
    for b, d, ents in ex.map(run, [(b, d) for b in BINS for d in DIAL]):
        for e in ents:
            cli[(b, d, Path(e['file']).name)] = ', '.join(f"{x['message'].split(chr(39))[1]} {x['line']}:{x['column']}" for x in e['diagnostics'] if x['code'] == 'W210') or '-'
out = ['| fixture | tclsh 8.4 / 8.5 / 8.6 / 9.0 / 9.1 | ' + ' | '.join(f'{b} {d}' for d in DIAL for b in BINS) + ' |', '|---|---|' + '---|' * (len(DIAL) * 3)]
for f in files:
    ts = []
    for v in ('8.4', '8.5', '8.6', '9.0', '9.1'):
        r = subprocess.run([os.path.expanduser(f'~/.local/bin/tclsh{v}'), str(f)], capture_output=True, text=True, stdin=subprocess.DEVNULL)
        ts.append('ok' if r.returncode == 0 else r.stderr.split('\n')[0].replace('|', '/')[:38])
    out.append(f'| {f.name} | ' + ' / '.join(ts) + ' | ' + ' | '.join(cli.get((b, d, f.name), '?') for d in DIAL for b in BINS) + ' |')
(mind / 'TABLE.md').write_text('\n'.join(out) + '\n'); print('\n'.join(out))
