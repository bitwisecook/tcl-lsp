#!/usr/bin/env python3
"""One tcl diag per run with CPU-time (user+sys) and wall time.  usage: run_cli_single.py fixed|base OUT.json dialect[,dialect] name-or-glob...
CPU time is the number to read: wall time on this shared host is inflated by other validators' load."""
import json, subprocess, sys, time, pathlib, os, resource, fnmatch
which, outp, dials = sys.argv[1], sys.argv[2], sys.argv[3].split(',')
pats = sys.argv[4:]
ROOT = pathlib.Path(__file__).resolve().parent.parent
BIN = {'fixed': '/home/user/rc3/target/debug/tcl', 'base': '/home/user/rc2/target/debug/tcl'}[which]
man = [m for m in json.load(open(ROOT / 'fixtures/manifest.json')) if any(fnmatch.fnmatch(m['name'], p) for p in pats)]
out = json.load(open(outp)) if os.path.exists(outp) else {}
for m in man:
    for d in dials:
        if m['dialect'] and m['dialect'] != d: continue
        f = ROOT / 'fixtures' / f"{m['name']}.tcl"
        r0 = resource.getrusage(resource.RUSAGE_CHILDREN); t0 = time.time()
        try:
            p = subprocess.run([BIN, 'diag', '--json', '--dialect', d, str(f)], capture_output=True, text=True, timeout=300)
            rc, err = p.returncode, None
            try:
                j = json.loads(p.stdout)
                diags = [[x['line'], x['column'], x['code'], x['message'][:100] if x['code'].startswith(('T', 'IRULE')) else ''] for e in j for x in e['diagnostics']]
            except Exception as e:
                diags, err = [], f'parse {e}'
        except subprocess.TimeoutExpired:
            rc, diags, err = -9, [], 'timeout>300s'
        r1 = resource.getrusage(resource.RUSAGE_CHILDREN)
        out.setdefault(m['name'], {})[d] = dict(diags=diags, rc=rc, err=err, wall=round(time.time() - t0, 2), cpu=round((r1.ru_utime - r0.ru_utime) + (r1.ru_stime - r0.ru_stime), 2))
        json.dump(out, open(outp, 'w'))
print('done', outp)
