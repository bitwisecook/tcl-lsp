#!/usr/bin/env python3
"""Batch `tcl opt` over fx/*.tcl for one binary x dialect x profile; store per-fixture output.

usage: run_opt.py LABEL BIN_DIR DIALECT PROFILE [BATCH]
Writes results/opt/LABEL/PROFILE/tclX.Y/NAME.tcl (rewritten source) and NAME.codes (O-codes),
plus timing.json.  A batch that fails or whose FXMARK split does not match is redone one file at
a time.
"""
import json, re, subprocess, sys, time
from pathlib import Path

root = Path(__file__).resolve().parent.parent
label, bindir, dialect, profile = sys.argv[1:5]
batch = int(sys.argv[5]) if len(sys.argv) > 5 else 40
only = Path(sys.argv[6]).read_text().split() if len(sys.argv) > 6 else None
import os
fx = root / os.environ.get('FX_DIR', 'fx')
SUB = os.environ.get('RES_SUB', 'opt')
out = root / 'results' / SUB / label / profile / dialect
out.mkdir(parents=True, exist_ok=True)
files = sorted(fx.glob('*.tcl'))
if only:
    files = [f for f in files if f.stem in only]
mark = re.compile(r'^puts "?FXMARK (\S+?)"?\s*$', re.M)
trailer = re.compile(r'\n*# -{10,}\n# optimised: .*\Z', re.S)
timing = {}


def run(args, timeout=900):
    t = time.time()
    p = subprocess.run([f'{bindir}/tcl', 'opt', '--dialect', dialect] + ([] if profile == 'default' else ['--profile', profile]) + [str(a) for a in args],
                       capture_output=True, timeout=timeout, cwd=str(fx))
    return p, time.time() - t


def split(text, names):
    m = trailer.search(text)
    codes = {}
    if m:
        tr = m.group(0)
        text = text[:m.start()]
        cur = None
        for line in tr.splitlines():
            if line.startswith('# file: '):
                cur = Path(line[8:]).stem
                codes.setdefault(cur, [])
            elif re.match(r'# O\d+', line) and cur:
                codes[cur].append(line[2:].split()[0])
            elif re.match(r'# (O\d+|W\d+)', line) and cur:
                codes[cur].append(line[2:].split()[0])
    pos = [(x.start(), x.group(1)) for x in mark.finditer(text)]
    if [n for _, n in pos] != names:
        return None
    res = {}
    for i, (s, n) in enumerate(pos):
        e = pos[i + 1][0] if i + 1 < len(pos) else len(text)
        res[n] = text[s:e].rstrip('\n') + '\n'
    return res, codes


def save(name, text, codes, err=''):
    (out / (name + '.tcl')).write_text(text)
    (out / (name + '.codes')).write_text(' '.join(codes))
    if err:
        (out / (name + '.err')).write_text(err)


for i in range(0, len(files), batch):
    grp = files[i:i + batch]
    names = [f.stem for f in grp]
    try:
        p, dt = run([f.name for f in grp])
    except subprocess.TimeoutExpired:
        p, dt = None, 900
    r = split(p.stdout.decode(errors='replace'), names) if p is not None and p.returncode == 0 else None
    if r:
        res, codes = r
        for n in names:
            save(n, res[n], codes.get(n, []))
        timing['batch%d' % i] = dt
        continue
    # fall back one at a time
    for f in grp:
        try:
            p, dt = run([f.name], timeout=120)
        except subprocess.TimeoutExpired:
            timing[f.stem] = 'TIMEOUT'
            (out / (f.stem + '.timeout')).write_text('timeout 120s')
            continue
        timing[f.stem] = dt
        r = split(p.stdout.decode(errors='replace'), [f.stem]) if p.returncode == 0 else None
        if r:
            res, codes = r
            save(f.stem, res[f.stem], codes.get(f.stem, []))
        else:
            (out / (f.stem + '.fail')).write_text('rc=%d\n%s\n%s' % (p.returncode, p.stdout.decode(errors='replace')[:2000], p.stderr.decode(errors='replace')[:2000]))
(out / 'timing.json').write_text(json.dumps(timing, indent=1))
print(label, profile, dialect, 'done', len(files))
