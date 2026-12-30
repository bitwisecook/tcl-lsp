# python3 same200.py BUILD diag|opt RUNS LIMIT FILE... : every run ends in time and prints the same
import subprocess,sys,os,hashlib,collections
from concurrent.futures import ThreadPoolExecutor
B,C,N,L=sys.argv[1],sys.argv[2],int(sys.argv[3]),float(sys.argv[4]);F=sys.argv[5:]
def run(f):
    a=['/home/user/bin/tcl-'+B,C]+(['--enable','W210'] if C=='diag' else [])+['--dialect','tcl8.6' if os.path.basename(f)=='walk.tcl' else 'tcl8.5',f]
    try:p=subprocess.run(a,capture_output=True,timeout=L);return f,hashlib.md5(p.stdout).hexdigest()[:8]+f' rc{p.returncode}'
    except subprocess.TimeoutExpired:return f,'HUNG'
r=collections.defaultdict(collections.Counter)
with ThreadPoolExecutor(4) as e:
    for f,h in e.map(run,[f for _ in range(N) for f in F]):r[f][h]+=1
for f in F:
    if len(r[f])>1 or 'HUNG' in r[f]:print(os.path.basename(f),dict(r[f]))
print(B,C,'files',len(F),'runs',N*len(F),'hung',sum(c['HUNG'] for c in r.values()),'files with differing output',sum(len([k for k in c if k!='HUNG'])>1 for c in r.values()))
