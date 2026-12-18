#!/usr/bin/env python3
"""usage: run_cli.py BIN(rc|rc5) FIXDIR TAG [versions...]  -> raw/{TAG}_{bin}_{v}.json, CPU times, timeouts. Chunks of 40, timeout 120 each."""
import sys, os, glob, json, subprocess, resource, time
D = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
b, fixdir, tag, *vers = sys.argv[1:]
vers = vers or ['8.4','8.5','8.6','9.0','9.1']
files = sorted(glob.glob(fixdir + '/*.tcl'))
CH = int(os.environ.get("CH", "40"))
for v in vers:
    out = {}; cpu = 0.0; timeouts = []
    for i in range(0, len(files), CH):
        chunk = files[i:i+CH]
        r0 = resource.getrusage(resource.RUSAGE_CHILDREN)
        try:
            p = subprocess.run([f'/home/user/{b}/target/debug/tcl','diag','--dialect',f'tcl{v}','--json']+chunk,
                               capture_output=True, text=True, timeout=120)
            r1 = resource.getrusage(resource.RUSAGE_CHILDREN)
            cpu += (r1.ru_utime-r0.ru_utime)+(r1.ru_stime-r0.ru_stime)
            try:
                for e in json.loads(p.stdout): out[e['file']] = e['diagnostics']
            except Exception as ex:
                timeouts.append(('badjson', chunk[0], str(ex)[:80], p.stderr[-200:]))
        except subprocess.TimeoutExpired:
            r1 = resource.getrusage(resource.RUSAGE_CHILDREN)
            cpu += (r1.ru_utime-r0.ru_utime)+(r1.ru_stime-r0.ru_stime)
            timeouts.append(('timeout', chunk[0], chunk[-1]))
    json.dump(out, open(f'{D}/raw/{tag}_{b}_{v}.json','w'))
    json.dump(dict(cpu_s=round(cpu,1), n=len(out), timeouts=timeouts), open(f'{D}/raw/{tag}_{b}_{v}.meta','w'))
    print(b, v, 'cpu', round(cpu,1), 'files', len(out), 'timeouts', len(timeouts), flush=True)
