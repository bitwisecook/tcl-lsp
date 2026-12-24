"""Compare W140 with real Tcl. Usage: replay.py TCL_BINARY TCLSH_DIR OUT.tsv"""
import concurrent.futures as f, json, os, subprocess, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cases, cases2, cases3, cases4
tcl, shells, out = sys.argv[1:4]
R = ['8.4', '8.5', '8.6', '9.0', '9.1']
P = {f'{m.__name__}/{n}': s for m in (cases, cases2, cases3, cases4) for n, (s, _) in m.C.items()}
tmp = tempfile.mkdtemp()
def one(a):
    n, r = a
    p = os.path.join(tmp, n.replace('/', '_') + '.tcl')
    open(p, 'w').write(P[n]) if not os.path.exists(p) else None
    t = subprocess.run([f'{shells}/tclsh{r}', p], capture_output=True, text=True, timeout=30)
    d = subprocess.run([tcl, 'diag', '--json', '--dialect', f'tcl{r}', p], capture_output=True, text=True)
    lines = []
    def walk(o):
        if isinstance(o, dict):
            if o.get('code') == 'W140':
                lines.append(o.get('line') or o['range']['start'].get('line'))
            for v in o.values(): walk(v)
        elif isinstance(o, list):
            for v in o: walk(v)
    walk(json.loads(d.stdout))
    raises = 'could not find interpreter' in t.stderr
    verdict = 'agree' if bool(lines) == raises else 'missed' if raises else 'extra'
    return n, r, 'raises' if raises else 'ok', ','.join(map(str, lines)), verdict, t.stderr.split('\n')[0]
for n in P: open(os.path.join(tmp, n.replace('/', '_') + '.tcl'), 'w').write(P[n])
with f.ThreadPoolExecutor(4) as ex, open(out, 'w', buffering=1) as o:
    print('program', 'tcl', 'tclsh', 'w140_lines', 'verdict', 'stderr', sep='\t', file=o)
    for row in ex.map(one, [(n, r) for n in P for r in R]): print(*row, sep='\t', file=o)
