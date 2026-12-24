# p.py bins...: scripts given to a child interpreter, original against optimised, and all diagnostics
import subprocess,sys,re
from concurrent.futures import ThreadPoolExecutor
C={'ie':'interp eval i {%s}','ie2':'interp eval {i} {%s}','ce':'i eval {%s}','ih':'interp invokehidden i eval {%s}','ieq':'interp eval i "%s"','iel':'interp eval i set a 1','inv':'interp invokehidden i set a 1','self':'interp eval {} {%s}','slv':'$c eval {%s}','iev':'interp eval $c {%s}'}
S={'set':'set a 1','inc':'incr a','uns':'unset a','app':'append a z','rd':'set a','glo':'global a; set a 7','proc':'proc h {} {return child}; h','ren':'rename puts pp','for':'for {set a 0} {$a < 3} {incr a} {}','arr':'array set a {x 1}','ret':'return $a','upv':'upvar 1 a a; set a 3','err':'error $a','if':'if {$a} {set a 0}'}
F={'cs':'set r [%c]','st':'%c','ca':'catch {%c} r','caw':'if {[catch {%c} r]} {puts e}','ex':'puts [expr {[string length [%c]] + 1}]','q':'puts "<[%c]>"','ls':'puts [list [%c] $a]','nest':'set r [string cat [%c] $a]','if':'if {[string length [%c]]} {puts y}','ns':'set r [namespace eval :: {%c}]','wh':'foreach q {1 2} {set r [%c]}'}
P={'p':'proc h {} {return parent}\nproc p {c} {set a 5; set r 0; %x; puts "$a $r [h]"; incr a; return $a}\nputs [catch {p i} m]:$m\n','g':'proc h {} {return parent}\nset c i; set a 5; set r 0; catch {%x}; puts "$a $r [h]"; incr a; puts $a\n','un':'proc h {} {return parent}\nproc p {c} {set r 0; %x; puts [info exists a]; puts $a; return $r}\nputs [catch {p i} m]:$m\n'}
X={}
for c,x in C.items():
  for s,y in S.items():
    if '%s' not in x and s!='set':continue
    if x.endswith('"%s"'):y=y.replace('$','\\$')
    for f,z in F.items():
      for p,w in P.items():X[f'{c}.{s}.{f}.{p}']='interp create i\ni eval {set a 40}\n'+w.replace('%x',z.replace('%c',x.replace('%s',y)))
T='/usr/local/bin/tclsh8.6'
def run(p):
    r=subprocess.run([T,p],capture_output=True,text=True,timeout=10);return r.returncode,r.stdout
def f(k):
    p=f't/{k}.tcl';open(p,'w').write(X[k]);w=run(p);o={}
    for b in sys.argv[2:]:
        q=f't/{k}-{b}.tcl';s=subprocess.run(['../../bin/tcl-'+b,'opt','--dialect','tcl8.6','--profile','aggressive',p],capture_output=True,text=True).stdout;open(q,'w').write(s)
        d=subprocess.run(['../../bin/tcl-'+b,'diag','--dialect','tcl8.6',p],capture_output=True,text=True).stdout
        o[b]=(run(q)==w,' '.join(sorted(m[2]+'@'+m[1] for m in re.finditer(r':(\d+):\d+: \w+ +([A-Z]+\d+)',d))))
    return k,o
with ThreadPoolExecutor(6) as e:L=list(e.map(f,list(X)[int(sys.argv[1].split("/")[0])::int(sys.argv[1].split("/")[1])]))
print(len(L));B=sys.argv[2:]
for b in B:
    bad=[k for k,o in L if not o[b][0]];print(b,'wrong',len(bad),bad[:12])
import collections
for b in B[:-1]:
    c=collections.Counter();ex={}
    for k,o in L:
        x,y=o[b][1].split(),o[B[-1]][1].split()
        for t,z in(('ADDED',set(x)-set(y)),('LOST',set(y)-set(x))):
            for q in z:n=(t,q.split('@')[0]);c[n]+=1;ex.setdefault(n,[]).append(k)
    for n,v in c.most_common():print(b,n,v,ex[n][:4])
