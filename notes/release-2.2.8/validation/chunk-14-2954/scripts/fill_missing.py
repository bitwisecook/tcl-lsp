#!/usr/bin/env python3
"""Run files missing from a corpus json one at a time (timeout 120) and merge. usage: fill_missing.py BIN TAG DIALECT FIXDIR"""
import sys, os, json, glob, subprocess, resource
D = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
b, tag, v, fixdir = sys.argv[1:]
jp = f'{D}/raw/{tag}_{b}_{v}.json'; mp = f'{D}/raw/{tag}_{b}_{v}.meta'
out = json.load(open(jp)); meta = json.load(open(mp))
meta.setdefault('single_timeouts', []); meta.setdefault('single_cpu_s', 0.0)
for f in sorted(glob.glob(fixdir + '/*.tcl')):
    if f in out: continue
    r0 = resource.getrusage(resource.RUSAGE_CHILDREN)
    try:
        p = subprocess.run([f'/home/user/{b}/target/debug/tcl', 'diag', '--dialect', f'tcl{v}', '--json', f], capture_output=True, text=True, timeout=120)
        for e in json.loads(p.stdout): out[e['file']] = e['diagnostics']
    except subprocess.TimeoutExpired:
        meta['single_timeouts'].append(os.path.basename(f))
    r1 = resource.getrusage(resource.RUSAGE_CHILDREN)
    meta['single_cpu_s'] += (r1.ru_utime - r0.ru_utime) + (r1.ru_stime - r0.ru_stime)
    print(b, v, os.path.basename(f), 'cpu', round(meta['single_cpu_s'], 1), flush=True)
meta['single_cpu_s'] = round(meta['single_cpu_s'], 1)
json.dump(out, open(jp, 'w')); json.dump(meta, open(mp, 'w'))
