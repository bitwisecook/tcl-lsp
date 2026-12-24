import subprocess,sys,itertools,os
from concurrent.futures import ThreadPoolExecutor as P
S='/tmp/claude-0/s/942047436202/scratchpad/'; V=sys.argv[1]
tm=['{{[set i 7]}}','{[set i 7]}','{x {[incr i]}}','{{[unset i]}}','{a "[set i 7]"}','{$g{[set i 7]}}']
fl=['-nocommands','-nocommands -novariables','-nobackslashes -nocommands','-noc','']
ho=['subst F T','set z [subst F T]','puts [subst F T]','if 1 {subst F T}','catch {subst F T}','foreach q {1 2} {subst F T}','::subst F T','if {[subst F T] ne "q"} {puts y}','puts "<[subst F T]>"']
en=['puts $i','puts $i$g','set i 3; puts $i','incr i; puts $i','if {$i} {puts a} else {puts b}']
wr=['proc p {} {set g 1; set i 0; %s}\np\n','set g 1; set i 0; %s\n']
L=[(w%(h.replace('F',f).replace('T',t)+'; '+e)) for w in wr for h in ho for f in fl for t in tm for e in en]
def run(c,i): 
    try: return subprocess.run(c,capture_output=True,text=True,timeout=60)
    except subprocess.TimeoutExpired: return None
def one(a):
    n,p=a; f=f'{S}sc/g{V}_{n}.tcl'; open(f,'w').write(p); r=run(['tclsh'+V,f],0); w=(r.stdout,r.returncode); out=[]
    for b in ('prC6/tcl','ei/tclR'):
        o=run([S+b,'opt','--profile','full','--dialect','tcl'+V,f],0); g=f+'.o'; open(g,'w').write(o.stdout); r=run(['tclsh'+V,g],0); out.append((r.stdout,r.returncode)==w); os.remove(g)
    os.remove(f); return p,out
with P(4) as x: R=list(x.map(one,enumerate(L)))
print(V,len(L),'before wrong',sum(not o[0] for _,o in R),'now wrong',sum(not o[1] for _,o in R),'worse',sum(o[0] and not o[1] for _,o in R))
for p,o in R:
    if not o[1]: print('WORSE' if o[0] else 'old  ',p.replace('\n',' | '))
