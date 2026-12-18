#!/usr/bin/env python3
"""Run tclsh on every original and every rewritten fixture; write results/cmp-<profile>.json.

usage: compare.py PROFILE [LABEL ...]   (default labels: fixed base)
For each (label, version, fixture): MATCH or MISMATCH (stdout, stderr first line, exit status).
"""
import json, os, re, subprocess, sys, tempfile, shutil
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor

root = Path(__file__).resolve().parent.parent
profile = sys.argv[1]
labels = sys.argv[2:] or ['fixed', 'base']
VERS = ['8.4', '8.5', '8.6', '9.0', '9.1']
fx = root / os.environ.get('FX_DIR', 'fx')
SUB = os.environ.get('RES_SUB', 'opt')
STDIN = os.environ.get('STDIN_TEXT')
TAG = os.environ.get('CMP_TAG', '')
tmp = Path(tempfile.mkdtemp(prefix='cmp3001-', dir=os.environ.get('TMPDIR', '/tmp')))
norm_line = re.compile(r'line \d+')


def tclsh(v, path, cwd):
    try:
        p = subprocess.run([str(Path.home() / f'.local/bin/tclsh{v}'), path.name], stdin=(subprocess.DEVNULL if STDIN is None else None), input=(STDIN.encode() if STDIN is not None else None),
                           capture_output=True, timeout=10, cwd=str(cwd))
        return {'rc': p.returncode, 'out': p.stdout.decode(errors='replace'),
                'err': p.stderr.decode(errors='replace')}
    except subprocess.TimeoutExpired as e:
        return {'rc': 'TIMEOUT', 'out': (e.stdout or b'').decode(errors='replace'), 'err': ''}


def norm(r):
    err = norm_line.sub('line N', r['err'])
    return (r['rc'], r['out'], err.split('\n', 1)[0])


orig_cache = root / 'results' / ('orig%s.json' % TAG)
if orig_cache.exists():
    orig = json.loads(orig_cache.read_text())
else:
    orig = {}


def do_orig(args):
    v, f = args
    d = tmp / 'o' / v
    d.mkdir(parents=True, exist_ok=True)
    shutil.copy(f, d / f.name)
    return v, f.stem, tclsh(v, d / f.name, d)


todo = [(v, f) for v in VERS for f in sorted(fx.glob('*.tcl')) if f.stem not in orig.get(v, {})]
with ThreadPoolExecutor(6) as ex:
    for v, n, r in ex.map(do_orig, todo):
        orig.setdefault(v, {})[n] = r
orig_cache.write_text(json.dumps(orig))


def do_opt(args):
    label, v, f = args
    src = root / 'results' / SUB / label / profile / f'tcl{v}' / f.name
    if not src.exists():
        return label, v, f.stem, None
    d = tmp / label / v
    d.mkdir(parents=True, exist_ok=True)
    dst = d / f.name
    # rewritten source, minus the optimiser's trailing comment block (it is only a comment)
    dst.write_text(src.read_text())
    return label, v, f.stem, tclsh(v, dst, d)


res = {}
jobs = [(l, v, f) for l in labels for v in VERS for f in sorted(fx.glob('*.tcl'))]
with ThreadPoolExecutor(6) as ex:
    for label, v, n, r in ex.map(do_opt, jobs):
        if r is None:
            res.setdefault(label, {}).setdefault(v, {})[n] = {'status': 'NOOPT'}
            continue
        o = orig[v][n]
        entry = {'orig_rc': o['rc'], 'opt_rc': r['rc']}
        if norm(o) == norm(r):
            entry['status'] = 'MATCH'
            if o['err'] != r['err'] and norm_line.sub('line N', o['err']) != norm_line.sub('line N', r['err']):
                entry['stderr_full_differs'] = True
        else:
            entry['status'] = 'MISMATCH'
            entry['orig_out'] = o['out'][:600]; entry['opt_out'] = r['out'][:600]
            entry['orig_err'] = o['err'][:300]; entry['opt_err'] = r['err'][:300]
        entry['orig_ok'] = o['rc'] == 0
        res.setdefault(label, {}).setdefault(v, {})[n] = entry
(root / 'results' / f'cmp{TAG}-{profile}.json').write_text(json.dumps(res, indent=1, sort_keys=True))
for l in res:
    from collections import Counter
    c = Counter(e['status'] for v in res[l].values() for e in v.values())
    print(l, profile, dict(c))
shutil.rmtree(tmp, ignore_errors=True)
