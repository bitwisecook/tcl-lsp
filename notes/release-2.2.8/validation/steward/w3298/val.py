import subprocess,tempfile,os,re,sys
from concurrent.futures import ThreadPoolExecutor
def run(a):
    try:
        p=subprocess.run(a,capture_output=True,text=True,timeout=8,errors='replace',stdin=subprocess.DEVNULL)
        return p.stdout.strip()+(' ERR '+re.sub(r'\S*/\w\.tcl\S*','F',p.stderr.strip().split('\n')[0]) if p.returncode else '')
    except subprocess.TimeoutExpired:return 'TIMEOUT'
def opt(b,v,f,prof='full'):return subprocess.run([b,'opt','--profile',prof,'--dialect','tcl'+v,f],capture_output=True,text=True,timeout=30).stdout
def go(P,bins,V=('8.4','8.5','8.6','9.0','9.1')):
    def one(j):
        k,s,v=j
        with tempfile.TemporaryDirectory(dir='.') as d:
            a=d+'/a.tcl';open(a,'w').write(s+'\n');w=run(['tclsh'+v,a]);r=[]
            for b in bins:
                o=opt(b,v,a);q=d+'/b.tcl';open(q,'w').write(o.split('\n\n\n# ---')[0]);g=run(['tclsh'+v,q]);r.append((g==w,g,o))
            return j,w,r
    tot=[0]*len(bins);n=0;bad=[]
    with ThreadPoolExecutor(4) as e:
        for j,w,r in e.map(one,[(k,s,v) for k,s in P.items() for v in V]):
            n+=1
            for i,x in enumerate(r):tot[i]+=x[0]
            if not r[-1][0]:bad.append((j[0],j[2],w[:60],r[-1][1][:80]))
    print(n,'rows; right:',tot)
    for b in bad:print('BAD',b)
