# cn.py V bins...: files with a computed procedure name; warnings as in the last bin, rewrites right when the name replaces a builtin or a procedure
import subprocess,sys,re,collections,os
from concurrent.futures import ThreadPoolExecutor
V=sys.argv[1];B=sys.argv[2:];os.makedirs('cn',exist_ok=True)
D={'fe':'foreach n {%n b9} {proc $n args {%b}}','hlp':'proc def {n b} {uplevel #0 [list proc $n args $b]}\ndef %n {%b}','hlp2':'proc def {n b} {proc ::$n args $b}\ndef %n {%b}','pre':'set n %n; proc ::$n args {%b}','ns':'set n %n; proc ::zz::$n args {%b}','ev':'eval "proc %n args {%b}"','cat':'set n %n; catch {proc $n args {%b}}','late':'proc go {n} {proc ::$n args {%b}}\ngo %n','par':'set n [string trim " %n "]; proc $n args {%b}','ren':'set n %n; rename $n old9; proc $n args {%b}'}
N={'lind':'lindex','fmt':'format','own':'zork','str':'string','hp':'h'}
Y={'rd':'upvar 1 v v; return $v','wr':'upvar 1 v v; set v 77; return 5','no':'return 5'}
U={'st':'set v 1; set r [%n a 0]; set v 2; puts $r$v','un':'set v 1; %n a 0; return ok','tw':'set v 1; %n a 0; puts $v; set v 3; puts $v','ug':'set u 1; %n a 0; puts ok','ex':'set v 4; puts [expr {[%n %d 5] + $v}]'}
P={f'{d}.{n}.{y}.{u}':'namespace eval zz {}\nproc h args {return h}\nproc zork args {return z}\n'+D[d].replace('%n',N[n]).replace('%b',Y[y])+'\nproc p {} {\n  '+U[u].replace('%n',N[n])+'\n}\nputs [catch {p} m]:$m\n' for d in D for n in N for y in Y for u in U}
K=sorted(P)
def run(f):
    r=subprocess.run(['tclsh'+V,f],capture_output=True,text=True,timeout=20,stdin=subprocess.DEVNULL);return r.returncode,r.stdout
def one(k):
    f=f'cn/{V}.{k}.tcl';open(f,'w').write(P[k]);o=run(f);R={}
    for b in B:
        x=subprocess.run(['../../bin/tcl-'+b,'opt','--profile','full','--dialect','tcl'+V,f],capture_output=True,text=True).stdout
        g=f'{f}.{b}';open(g,'w').write(x);w=subprocess.run(['../../bin/tcl-'+b,'diag','--dialect','tcl'+V,f],capture_output=True,text=True).stdout
        R[b]=run(g)==o,x.strip()!=P[k].strip(),set(re.findall(r'\.tcl:(\d+:\d+): \w+ +(\w\d+) ',w))
    return k,o,R
with ThreadPoolExecutor(6) as ex:X=list(ex.map(one,K))
print(V,len(K),'fail',sum(o[0]!=0 for k,o,R in X))
for b in B:
    w=[k for k,o,R in X if o[0]==0 and not R[b][0]];print(b,'wrong',len(w),'changed',sum(R[b][1] for k,o,R in X),*[dict(collections.Counter(k.split('.')[i] for k in w)) for i in range(4)],w[:5])
l=B[-1]
for b in B[:-1]:
    for t,f in(('ADDED',lambda R:R[b][2]-R[l][2]),('GONE',lambda R:R[l][2]-R[b][2])):
        c=collections.defaultdict(list)
        for k,o,R in X:
            for _,x in f(R):c[x].append(k)
        print(b,'vs',l,t,{x:(len(v),v[:3]) for x,v in c.items()})
