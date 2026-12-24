"""run.py TCL VERSIONS: optimise each program, compare output with the original."""
import json,subprocess,sys,os,re,tempfile,collections
from concurrent.futures import ThreadPoolExecutor
S='/tmp/claude-0/s/431848719114/scratchpad/'; T=S+'bin/'+sys.argv[1]; vs=sys.argv[2].split(',')
P=json.load(open(S+'xp/p.json'))
if len(sys.argv)>3: P={k:v for k,v in P.items() if re.search(sys.argv[3],k)}
top=[[k] for k in P if '\nputs [catch' not in P[k]]; pr=[k for k in P if '\nputs [catch' in P[k]]
J=[(v,b) for v in vs for b in top+[pr[i:i+15] for i in range(0,len(pr),15)]]
def job(a):
    v,ks=a; d=tempfile.mkdtemp(dir='/dev/shm'); t=''
    for i,k in enumerate(ks): t+='puts -nonewline "\\001"\n'+(re.sub(r'\bp\b',f'p{i}',re.sub(r'\{\{p\b','{{p',P[k])) if len(ks)>1 else P[k])
    open(d+'/a.tcl','w').write(t); o=subprocess.run([T,'opt','--profile','full','--dialect','tcl'+v,d+'/a.tcl'],capture_output=True,text=True)
    open(d+'/b.tcl','w').write(o.stdout)
    def r(f):
        try: q=subprocess.run([S+'pin/tclsh'+v,d+f],capture_output=True,text=True,timeout=20); s=q.stdout+q.stderr.split('\n')[0]
        except subprocess.TimeoutExpired: s='TIMEOUT'
        x=s.split('\x01')[1:]; return x if len(x)==len(ks) else [s]*len(ks)
    A,B=r('/a.tcl'),r('/b.tcl'); subprocess.run(['rm','-r',d]); m=re.findall(r'^# (O\d+)',o.stdout,re.M)
    return [(v,k,A[i],B[i],o.stdout if len(ks)==1 else '\n'.join(l for l in o.stdout.split('\n') if re.search(rf'proc p{i}\b',l))) for i,k in enumerate(ks)],len(m)
with ThreadPoolExecutor(4) as x: R=list(x.map(job,J))
bad=[r for q,_ in R for r in q if r[2]!=r[3]]; to=sum(r[2]=='TIMEOUT' for q,_ in R for r in q)
print(sys.argv[1],len(P)*len(vs),'runs,',len(bad),'wrong,',sum(n for _,n in R),'rewrites,',to,'timeouts')
json.dump(bad,open(S+f'xp/bad-{sys.argv[1]}.json','w'))
c=collections.Counter(re.sub(r'-\d+-','-*-',b[1]) for b in bad)
for k,n in list(c.items())[:30]: print(' ',k,n)
