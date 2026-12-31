# python3 fmt.py NEW OLD: format every Tcllib/Tcl file with both; compare without comments; format twice; complete?
import subprocess,os,re,sys,glob
from concurrent.futures import ThreadPoolExecutor
B=os.path.expanduser('~/src/tcl-lsp-steward/bin/tcl-');N,O=sys.argv[1:3]
F=[f for r in sys.argv[3:] for f in glob.glob(r+'/**/*.tcl',recursive=True)]
def fm(b,f):
    p=subprocess.run([B+b,'format',f],capture_output=True,timeout=120);return p.stdout
def strip(t): # code without white space and without the comments that stand alone or after ;
    t=re.sub(rb'(?m)^[ \t]*#.*(?:\\\n.*)*$',b'',t);t=re.sub(rb'(?m);[ \t]*#.*$',b'',t);return re.sub(rb'[\s;]+',b'',t)
def one(f):
    try:
        a,b=fm(N,f),fm(O,f)
        W=f'/tmp/steward-fmt/{abs(hash(f))}.tcl';open(W,'wb').write(a);t=fm(N,W);os.remove(W)
        cs=lambda x:sorted(re.sub(rb'\s+',b' ',c).strip() for c in re.findall(rb'(?m)(?:^[ \t]*|;[ \t]*)(#.*)$',x))
        return f,a!=b,strip(a)!=strip(b),t!=a,cs(a)!=cs(b),not a
    except Exception as e:return f,0,0,0,0,repr(e)[:80]
os.makedirs('/tmp/steward-fmt',exist_ok=True)
R=list(ThreadPoolExecutor(6).map(one,F))
print(len(R),'changed',sum(r[1] for r in R),'code differs',sum(r[2] for r in R),'not stable',sum(r[3] for r in R),'comment texts differ',sum(r[4] for r in R),'fail',sum(bool(r[5]) for r in R))
for i,n in ((2,'code'),(4,'comments'),(3,'unstable'),(5,'fail')):print(n,[os.path.basename(r[0]) for r in R if r[i]][:12])
