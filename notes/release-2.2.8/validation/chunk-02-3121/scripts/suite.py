#!/usr/bin/env python3
"""suite.py FIXDIR NAME [--bins fixed,base,base0] [--dialects ...]
Runs tclsh 8.4..9.1 (oracle) and `tcl diag --json` for each binary x dialect over FIXDIR/*.tcl (batched).
Writes results/NAME-oracle.json, results/NAME-cli-<bin>.json ({dialect:{stem:[W210 diags]}})."""
import json, re, subprocess, sys, time
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
root = Path(__file__).resolve().parent.parent
BINS = {'fixed': '/home/user/rc2/target/debug/tcl', 'base': '/home/user/rc/target/debug/tcl',
        'base0': '/tmp/claude-0/s/252694261972/scratchpad/keep/base0/tcl'}
DIAL = ['tcl8.4', 'tcl8.5', 'tcl8.6', 'tcl9.0', 'tcl9.1']
VERS = ['8.4', '8.5', '8.6', '9.0', '9.1']
fx = Path(sys.argv[1]).resolve(); name = sys.argv[2]
sel = BINS if '--bins' not in sys.argv else {b: BINS[b] for b in sys.argv[sys.argv.index('--bins') + 1].split(',')}
files = sorted(fx.glob('*.tcl'))
res = root / 'results'; res.mkdir(exist_ok=True)
rx = re.compile(r'can\'t read "([^"(]+)(?:\(([^"]*)\))?": (no such variable|no such element in array|variable isn\'t array)')
def orc(a):
    f, v = a
    try:
        p = subprocess.run([str(Path.home() / f'.local/bin/tclsh{v}'), str(f)], stdin=subprocess.DEVNULL, capture_output=True, timeout=10, cwd=str(fx))
    except subprocess.TimeoutExpired:
        return f.stem, v, {'kind': 'TIMEOUT'}
    first = p.stderr.decode(errors='replace').split('\n', 1)[0]
    if p.returncode == 0: return f.stem, v, {'kind': 'OK'}
    m = rx.match(first)
    if m: return f.stem, v, {'kind': 'FAIL', 'var': m.group(1), 'msg': first}
    return f.stem, v, {'kind': 'ERR', 'msg': first[:200]}
op = res / f'{name}-oracle.json'
if not op.exists():
    o = {}
    with ThreadPoolExecutor(4) as ex:
        for stem, v, r in ex.map(orc, [(f, v) for f in files for v in VERS]): o.setdefault(stem, {})[v] = r
    op.write_text(json.dumps(o, indent=1, sort_keys=True))
def cli(b, d):
    t = time.time()
    chunks = [files[i:i + 100] for i in range(0, len(files), 100)]
    out = {}
    for ch in chunks:
        p = subprocess.run([BINS[b], 'diag', '--dialect', d, '--json'] + [str(f) for f in ch], capture_output=True, timeout=1800)
        if p.returncode not in (0, 1): print('ERR', b, d, p.returncode, p.stderr[:200], flush=True); continue
        for ent in json.loads(p.stdout):
            out[Path(ent['file']).stem] = [x for x in ent['diagnostics'] if x['code'] == 'W210']
    return b, d, out, time.time() - t
for b in sel:
    pass
with ThreadPoolExecutor(3) as ex:
    futs = [ex.submit(cli, b, d) for b in sel for d in DIAL]
    allr = {}
    for fu in futs:
        b, d, out, dt = fu.result(); allr.setdefault(b, {})[d] = out; print(name, b, d, len(out), f'{dt:.0f}s', flush=True)
for b, r in allr.items():
    (res / f'{name}-cli-{b}.json').write_text(json.dumps(r, indent=1, sort_keys=True))
