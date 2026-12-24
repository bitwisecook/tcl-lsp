"""Differential check: original v optimised/minified under matching pinned Tcl.
usage: diff.py [-b tcl] [-r 8.6,9.0] [-m opt,agg,min,minagg] [-v] cases.tcl...   cases split by '### name' lines"""
import argparse, concurrent.futures as cf, os, re, subprocess, sys, tempfile
R=os.environ['TCL_TREES'].rstrip('/')+'/'
SH={'8.4':'tcl8.4.20','8.5':'tcl8.5.19','8.6':'tcl8.6.18','9.0':'tcl9.0.5','9.1':'tcl9.1.0'}
MODES={'opt':['opt'],'agg':['opt','--profile','aggressive'],'std':['opt','--profile','standard'],'read':['opt','--profile','readability'],'min':['minify'],'mincomp':['minify','--compact'],'minagg':['minify','--aggressive','--isolated']}
a=argparse.ArgumentParser(); a.add_argument('-b',required=True); a.add_argument('-r',default=','.join(SH)); a.add_argument('-m',default='opt,agg'); a.add_argument('-v',action='store_true'); a.add_argument('-k',default=''); a.add_argument('files',nargs='+')
o=a.parse_args()
def run(cmd,**k):
    try: return subprocess.run(cmd,capture_output=True,timeout=20,**k)
    except subprocess.TimeoutExpired: return subprocess.CompletedProcess(cmd,'timeout',b'',b'')
def tcl(r,src,d,n):
    p=os.path.join(d,n,'s.tcl'); os.makedirs(os.path.dirname(p),exist_ok=True); open(p,'wb').write(src)
    c=run([R+SH[r]+'/unix/tclsh','s.tcl'],cwd=os.path.dirname(p),env={**os.environ,'TCL_LIBRARY':R+SH[r]+'/library'})
    return c.returncode,c.stdout,c.stderr
import functools
@functools.lru_cache(None)
def orig(r,src):
    with tempfile.TemporaryDirectory() as d: return tcl(r,src.encode(),d,'a')
def one(j):
    name,src,r,m=j
    with tempfile.TemporaryDirectory() as d:
        p=d+'/i.tcl'; open(p,'w').write(src)
        x=run([o.b,*MODES[m],'--no-colour','--dialect','tcl'+r,p] if m[0]!='m' else [o.b,*MODES[m],'--no-colour','--dialect','tcl'+r,p])
        if x.returncode: return j,'TOOLFAIL',x.stderr.decode(),None,None
        A=orig(r,src); B=tcl(r,x.stdout,d,'b')
        # error traces quote source; compare the message line of stderr
        f=lambda t:(t[0],t[1],t[2].split(b'\n')[0])
        return j,'ok' if f(A)==f(B) else 'DIFF',x.stdout.decode(),A,B
jobs=[]
for fn in o.files:
    for b in re.split(r'(?m)^### ',open(fn).read())[1:]:
        n,s=b.split('\n',1)
        if o.k in n: jobs+=[(n,s,r,m) for r in o.r.split(',') for m in o.m.split(',')]
bad={}; 
with cf.ThreadPoolExecutor(4) as ex:
    for j,st,out,A,B in ex.map(one,jobs):
        if o.v and j[2]==o.r.split(',')[0]: print(f'--- {j[0]} {j[2]} {j[3]} {st}\n{out}')
        if st!='ok': bad.setdefault((j[0],j[3]),[]).append((j[2],st,out,A,B))
for (n,m),l in bad.items():
    r,st,out,A,B=l[-1]
    print(f'\n=== {st} {n} [{m}] on {",".join(x[0] for x in l)}\n{out.rstrip()}\n  want {A}\n  got  {B}')
print(f'\n{len(jobs)} runs, {sum(map(len,bad.values()))} bad in {len(bad)} case/modes')
sys.exit(bool(bad))
