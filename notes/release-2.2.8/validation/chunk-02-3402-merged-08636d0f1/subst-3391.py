# subst programs for review finding 5044221040, stratified: every (flag,template) with sampled hosts/ends
import subprocess,sys,os
from concurrent.futures import ThreadPoolExecutor as P
V=sys.argv[1]; K=int(sys.argv[2]); OFF=int(sys.argv[3])
B=['/home/user/w/base/target/ci/tcl','/home/user/w/p3391/target/ci/tcl']; S='/tmp/sc/run/'; os.makedirs(S,exist_ok=True)
tm=['{{[set i 7]}}','{[set i 7]}','{x {[incr i]}}','{{[unset i]}}','{a "[set i 7]"}','{$g{[set i 7]}}']
fl=['-nocommands','-nocommands -novariables','-nobackslashes -nocommands','-noc','']
ho=['subst F T','set z [subst F T]','puts [subst F T]','if 1 {subst F T}','catch {subst F T}','foreach q {1 2} {subst F T}','::subst F T','if {[subst F T] ne "q"} {puts y}','puts "<[subst F T]>"']
en=['puts $i','puts $i$g','set i 3; puts $i','incr i; puts $i','if {$i} {puts a} else {puts b}']
wr=['proc p {} {set g 1; set i 0; %s}\np\n','set g 1; set i 0; %s\n']
L=[(w%(h.replace('F',f).replace('T',t)+'; '+e)) for w in wr for h in ho for f in fl for t in tm for e in en][OFF::K]
def run(c): return subprocess.run(c,capture_output=True,text=True,timeout=60)
def tc(p,n):
    f=f'{S}{V}_{n}.tcl'; open(f,'w').write(p); r=run(['tclsh'+V,f]); return f,(r.stdout,r.returncode)
def one(a):
    n,p=a; f,w=tc(p,n); out=[]
    for b in B:
        o=run([b,'opt','--profile','full','--dialect','tcl'+V,f]); assert o.returncode==0,o.stderr
        g,r=tc(o.stdout,f'{n}o{len(out)}'); out.append(r==w); os.remove(g)
    os.remove(f); return p,out
with P(4) as x: R=list(x.map(one,enumerate(L)))
W=[p for p,o in R if o[0] and not o[1]]; now=[p for p,o in R if not o[1]]
print(V,len(L),'before wrong',sum(not o[0] for _,o in R),'now wrong',len(now),'worse',len(W),'now wrong with a flag',sum('-no' in p for p in now))
print(*W[:10],sep='\n')
