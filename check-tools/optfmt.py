# optfmt.py NEW OLD : `tcl opt`, `tcl format` and `tcl minify` of every Tcllib file, byte by byte; exit code and stderr too
import subprocess,sys,re
from concurrent.futures import ThreadPoolExecutor
F=sorted(set(open('/tmp/steward/run/files-src').read().split()));n,o=sys.argv[1:3]
if len(sys.argv)>3:F=F[::int(sys.argv[3])]
def r(b,c,p):
    try:x=subprocess.run(['/home/user/bin/tcl-'+b,*c,p],capture_output=True,timeout=300);return x.returncode,x.stdout,re.sub(rb'\d+(\.\d+)? ?ms',b'T',x.stderr)
    except subprocess.TimeoutExpired:return 'timeout'
def one(a):c,p=a;return c,p,r(n,c,p),r(o,c,p)
for c in(['opt'],['format'],['minify']):
    with ThreadPoolExecutor(3) as e:R=list(e.map(one,[(c,p) for p in F]))
    d=[(p,x,y) for _,p,x,y in R if x!=y];print('==',*c,len(F),'files',sum(x!='timeout' and x[0]==0 for _,_,x,_ in R),'exit 0,',sum(len(x[1]) for _,_,x,_ in R if x!='timeout'),'bytes,',len(d),'differ',flush=True)
    for p,x,y in d[:20]:print('DIFF',c,p,str(x)[:200] if len(str(x))<300 else '')
