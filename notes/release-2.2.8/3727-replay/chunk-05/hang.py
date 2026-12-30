"""hangck.py BUILD [RUNS]: count runs that take over 5 s, per program of the cloud's hang set."""
import glob,os,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
D='/mnt/project-files/release-2.2.8/wtst/hang'
B=f'/tmp/steward/bin/tcl-{sys.argv[1]}'; R=int(sys.argv[2]) if len(sys.argv)>2 else 20
F=[f'{D}/files/8.5.00280.tcl']+sorted(glob.glob(f'{D}/*.tcl'))
def run(j):
    f,c=j
    try: subprocess.run([B,c,'--dialect','tcl8.5',f],capture_output=True,timeout=5); return j,0
    except subprocess.TimeoutExpired: return j,1
n={}
with ThreadPoolExecutor(4) as e:
    for j,h in e.map(run,[(f,c) for f in F for c in('opt','diag')]*R): n[j]=n.get(j,0)+h
for (f,c),h in n.items(): print(c,os.path.basename(f),f'{h}/{R}')
