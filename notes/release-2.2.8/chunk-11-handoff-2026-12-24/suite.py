"""Build once, then run every test binary of the given packages, three at a time."""
import json, subprocess, sys, re, os
from concurrent.futures import ThreadPoolExecutor
out, pk = sys.argv[1], sys.argv[2:]
args = ['cargo','test','--locked','--no-run','--message-format=json'] + [a for p in pk for a in ('-p', p)]
r = subprocess.run(args, stdout=subprocess.PIPE, stderr=open(out+'.build','w'), text=True)
if r.returncode: sys.exit('build failed: '+out+'.build')
bins = []
for l in r.stdout.splitlines():
    m = json.loads(l) if l.startswith('{') else {}
    if m.get('executable') and m.get('profile', {}).get('test'):
        bins.append((m['target']['name'], m['executable'], os.path.dirname(m['manifest_path'])))
env = dict(os.environ)
def go(b):
    r = subprocess.run([b[1], '--test-threads=2'], cwd=b[2], env=env, capture_output=True, text=True, errors='replace')
    open(f'{out}.{b[0]}.log','w').write(r.stdout + r.stderr); return b[0], r.returncode, r.stdout
P = F = 0
with ThreadPoolExecutor(3) as t:
    for n, rc, o in t.map(go, bins):
        for a, b in re.findall(r'(\d+) passed; (\d+) failed', o): P += int(a); F += int(b)
        if rc: print(n, 'rc', rc, *sorted(set(re.findall(r'^test (.*) \.\.\. FAILED', o, re.M))), sep='\n   ')
print(len(bins), 'binaries', P, 'pass', F, 'fail')
