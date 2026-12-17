#!/usr/bin/env python3
"""tcl diag --json per binary x dialect over all fixtures; results/cli-<bin>.json = {dialect: {stem: [W210 diags]}}"""
import json, subprocess, sys
from pathlib import Path
root = Path(__file__).resolve().parent.parent
fx = root / 'fx'
BINS = {'fixed': '/home/user/rc/target/debug/tcl',
        'base0': '/tmp/claude-0/s/252694261972/scratchpad/base0/target/debug/tcl',
        'base1': '/tmp/claude-0/s/252694261972/scratchpad/base1/target/debug/tcl'}
DIALECTS = ['tcl8.4', 'tcl8.5', 'tcl8.6', 'tcl9.0', 'tcl9.1']
files = sorted(fx.glob('*.tcl'))
single = len(sys.argv) > 1 and sys.argv[1] == 'single'
sel = [a for a in sys.argv[1:] if a in BINS] or list(BINS)
for name in sel:
    out = {}
    for d in DIALECTS:
        res = {}
        if single:
            groups = [[f] for f in files]
        else:
            groups = [files]
        for g in groups:
            p = subprocess.run([BINS[name], 'diag', '--dialect', d, '--json', '--show-suppressed'] + [str(f) for f in g],
                               capture_output=True, timeout=900)
            if p.returncode not in (0, 1):
                print('ERR', name, d, p.returncode, p.stderr[:300]); continue
            for ent in json.loads(p.stdout):
                stem = Path(ent['file']).stem
                res[stem] = [x for x in ent['diagnostics'] if x['code'] == 'W210']
                sup = [x for x in ent.get('suppressed', []) if 'W210' in (x.get('codes') or []) or x.get('code') == 'W210']
                if sup: res[stem + '#suppressed'] = sup
        out[d] = res
        print(name, d, len(res), flush=True)
    (root / 'results' / (f'cli-{name}{"-single" if single else ""}.json')).write_text(json.dumps(out, indent=1, sort_keys=True))
