"""Compare diagnostics and full-profile rewrites of two tcl binaries over a corpus."""
import concurrent.futures as cf, json, pathlib, subprocess, sys, os
base, cand, jobs = sys.argv[1], sys.argv[2], int(sys.argv[3])
roots = sys.argv[4:]
files = sorted({str(p) for r in roots for p in pathlib.Path(r).rglob('*.tcl') if p.stat().st_size < 120_000})
def run(b, args):
    try:
        p = subprocess.run([b, *args], capture_output=True, timeout=120)
        return p.returncode, p.stdout, p.stderr
    except subprocess.TimeoutExpired:
        return 'timeout'
def one(f):
    out = []
    for name, args in (('diag', ['diag','--json','--show-suppressed','--dialect','tcl8.6',f]), ('opt', ['opt','--profile','full','--dialect','tcl8.6',f])):
        a, b = run(base, args), run(cand, args)
        out.append((f, name, a == b, a == 'timeout' or b == 'timeout'))
    return out
with cf.ThreadPoolExecutor(jobs) as ex:
    rows = [r for rs in ex.map(one, files) for r in rs]
print(len(files), 'files', sum(r[2] for r in rows), 'same of', len(rows), 'timeouts', sum(r[3] for r in rows))
for r in rows:
    if not r[2]: print(r)
