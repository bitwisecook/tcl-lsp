#!/usr/bin/env python3
"""Rerun chunk-13 (#2952 TclVM half) validation fixtures against five tclsh releases.

Usage: python3 run.py [--tclvm PATH] [--tcl PATH] [--reference DIR]
Writes results.json and dis/*.txt next to this script. Exit 1 on any mismatch.
"""
import argparse, json, os, subprocess
from pathlib import Path

here = Path(__file__).resolve().parent
ap = argparse.ArgumentParser()
ap.add_argument('--tclvm', default='/home/user/rc/target/debug/tclvm')
ap.add_argument('--tcl', default='/home/user/rc/target/debug/tcl')
ap.add_argument('--reference', default=os.path.expanduser('~/.local/bin'))
a = ap.parse_args()
fx = here / 'fx'
wrapper = fx / 'source-wrapper.tcl'
fixtures = sorted(p for p in fx.glob('*.tcl') if p != wrapper)
versions = ['8.4', '8.5', '8.6', '9.0', '9.1']

def run(argv):
    p = subprocess.run(argv, capture_output=True, timeout=60)
    return {'exit': p.returncode, 'stdout': p.stdout.decode(errors='replace'),
            'stderr': p.stderr.decode(errors='replace')}

def bin_info(path):
    st = Path(path).stat()
    return {'path': str(path), 'mtime': st.st_mtime}

head = subprocess.run(['git', '-C', str(Path(a.tclvm).parents[2]), 'rev-parse', 'HEAD'],
                      capture_output=True, text=True).stdout.strip()
results = {'commit': head, 'tclvm': bin_info(a.tclvm), 'tcl': bin_info(a.tcl), 'cases': []}
mismatches = 0
for f in fixtures:
    modes = [('exec', [str(f)])]
    if not f.name.startswith('err-'):
        modes.append(('source', [str(wrapper), str(f)]))
    for v in versions:
        for mode, argv in modes:
            ref = run([str(Path(a.reference) / f'tclsh{v}'), *argv])
            got = run([a.tclvm, '--tcl-version', v, *argv])
            ok = ref == got
            mismatches += not ok
            results['cases'].append({'fixture': f.name, 'version': v, 'mode': mode,
                                     'match': ok, 'expected': ref, 'got': got})
            print(f"{'ok  ' if ok else 'DIFF'} {v} {mode:6} {f.name}")
dis = here / 'dis'
dis.mkdir(exist_ok=True)
for f in fixtures:
    for d in ('tcl8.4', 'tcl9.1'):
        out = run([a.tcl, 'dis', '--dialect', d, str(f)])
        (dis / f'{f.stem}.{d}.txt').write_text(out['stdout'] + out['stderr'])
total = len(results['cases'])
results['summary'] = {'total': total, 'match': total - mismatches, 'mismatch': mismatches}
(here / 'results.json').write_text(json.dumps(results, indent=1))
print(f'{total - mismatches}/{total} comparisons matched')
raise SystemExit(1 if mismatches else 0)
