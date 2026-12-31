# nw.py NEW OLD: `tcl opt` on 8.4 around doubles out of range, and equal text on 8.5 to 9.1
import subprocess,sys,tempfile,itertools
from concurrent.futures import ThreadPoolExecutor
B='/tmp/steward-sets/bin/';D=tempfile.mkdtemp(prefix='steward-nw');N,O=sys.argv[1:3]
V=['Inf','-Inf','NaN','1e400','-1e400','1e-400','1e300','2','0','0.0','0x10','abc']
C=['$b','!!$b','!!($b)','+$b','+($b)','- -$b','$b + 0','0 + $b','$b - 0','$b * 1','1 * $b','$b / 1','!!$b && 1','1 && !!$b','!!$b || 0','!(!!$b)','!!$b == 1','!!($b + 0)','+$b > 0','$b ? 1 : 0','!!$b ? 1 : 0','$b == $b','!!!$b']
S={'if':'proc p {} {set b %s; if {%s} {return yes}; return no}','while':'proc p {} {set b %s; while {%s} {return yes}; return no}','for':'proc p {} {set b %s; for {} {%s} {} {return yes}; return no}','expr':'proc p {} {set b %s; return [expr {%s}]}','elif':'proc p {} {set b %s; if {[clock seconds] < 5} {return z} elseif {%s} {return yes}; return no}','two':'proc p {} {set b 1; if {[clock seconds] > 5} {set b %s}; if {%s} {return yes}; return no}','glob':'set b %s\nif {[catch {if {%s} {set r yes} else {set r no}} m]} {set r $m}\nproc p {} {return $::r}'}
E='\nputs [catch p m]:$m\n';P=[(f'{k}.{v}.{c}',s%(v,c)+E) for (k,s),v,c in itertools.product(S.items(),V,C)]
def tc(v,t,i):
    f=f'{D}/{i}.t';open(f,'w').write(t);p=subprocess.run([B+'tclsh'+v,f],capture_output=True,text=True);return p.stdout,p.returncode
def opt(b,v,t,i,*a):
   
    f=f'{D}/{i}.opt.tcl';open(f,'w').write(t);r=subprocess.run([B+'tcl-'+b,'opt','--dialect','tcl'+v,*a,f],capture_output=True,text=True);assert 'proc p' in r.stdout,(f,r.stderr[:200]);return r.stdout
def do(j):
    i,(n,t)=j;w=tc('8.4',t,i);r=[n]
    for b in (N,O):r.append(tc('8.4',opt(b,'8.4',t,i),i)==w)
    r.append(all(opt(N,v,t,i)==opt(O,v,t,i) for v in ('8.5','8.6','9.0','9.1')));return r
with ThreadPoolExecutor(6) as e:R=list(e.map(do,enumerate(P)))
for k,b in ((1,N),(2,O)):
    w=[r[0] for r in R if not r[k]];print(b,len(R),'wrong',len(w),w[:12])
print('worse',[r[0] for r in R if r[2] and not r[1]][:9],'other text on 8.5 to 9.1',[r[0] for r in R if not r[3]][:9])
