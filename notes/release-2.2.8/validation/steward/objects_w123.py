# p.py bins…: neighbours of #3224 #2993 #2956 #3139 (last line is the probe) against tclsh 9.0
import subprocess,sys,re
from concurrent.futures import ThreadPoolExecutor
X={}
K='oo::class create K {method alpha {} {return hit}}\n'
# 3224: ways an object goes, then a call
G={'dest':'o destroy','qd':'::o destroy','ren':'rename o {}','rn2':'rename o p','var':'set v ::o; $v destroy','cls':'K destroy','none':'','my':'oo::define K method bye {} {my destroy}; o bye','cat':'catch {o destroy}','if1':'if 1 {o destroy}','pr':'proc z {} {o destroy}; z','ev':'eval {o destroy}','rec':'o destroy; K create o','sub':'set r [o destroy]','fe':'foreach q {o} {$q destroy}','ns':'namespace eval w {o destroy}'}
M={'crt':'K create o','cq':'K create ::o','set':'set w [K create o]','inh':'oo::class create J {superclass K}; J create o','nw':'K new; K create o'}
C={'g':'o alpha','q':'::o alpha','n':'namespace eval a {o alpha}','p':'proc c {} {o alpha}; c','s':'puts [o alpha]'}
for g in G:
  for m in M:
    for c in C:X[f'dst.{g}.{m}.{c}']=(K+M[m]+'\n'+(G[g]+'\n' if G[g] else '')+C[c]+'\n','W123',r'invalid command name')
# 2993
P={'own':'method configure args {return c}','sup':'superclass S','supc':'superclass T','mix':'mixin M','mixa':'mixin -append M','mixc':'mixin N','mixac':'mixin -append N','no':'','pre':'method configure args {next {*}$args}','un':'unexport configure; export configure'}
H='oo::class create M {method other {} {}}\noo::class create N {method configure args {return n}}\noo::configurable create S {property q}\noo::class create T {method configure args {return t}}\n'
for p in P:
  for a,l in(('bad','$o configure -nope 1'),('ok','$o configure -p 1'),('get','$o configure -nope'),('inh','$o configure -q 1')):
    for how,mk in(('new','set o [C new]'),('crt','C create x; set o x')):
      X[f'cfg.{p}.{a}.{how}']=(H+'oo::configurable create C {property p; '+P[p]+'}\n'+mk+'\n'+l+'\n','W127',r'bad property')
# 2956
D={'q':'proc ::oo::Helpers::cb {a} {list $a}','ne':'namespace eval ::oo::Helpers {proc cb {a} {list $a}}','both':'proc ::oo::Helpers::cb {a} {list $a}\nproc cb {a} {list g}','app':'namespace eval app {proc cb {a} {list $a}}'}
U={'g':'cb 1','gs':'puts [cb 1]','pr':'proc f {} {cb 1}; f','ns':'namespace eval app {cb 1}','m':'oo::class create E {method m {} {cb 1}}; [E new] m','ct':'oo::class create E {constructor {} {cb 1}}; E new','sm':'oo::class create E {self method m {} {cb 1}}; E m','od':'oo::object create e; oo::objdefine e method m {} {cb 1}; e m','bd':'oo::class create E {cb 1}','pm':'proc f {} {cb 1}; oo::class create E {method m {} {f}}; [E new] m'}
for d in D:
  for u in U:X[f'hlp.{d}.{u}']=(D[d]+'\n'+U[u]+'\n','W123',r'invalid command name')
def f(k):
    s,code,rx=X[k];p=f't/{k}.tcl';open(p,'w').write(s);n=s.count('\n')
    r=subprocess.run(['tclsh9.0',p],capture_output=True,text=True,timeout=15);e=r.stderr.split('\n')[0]
    if e and not re.search(rx,e):return k,'other '+e[:50],None
    o=[]
    for b in sys.argv[1:]:
        d=subprocess.run(['../../bin/tcl-'+b,'diag','--enable','W123','--dialect','tcl9.0',p],capture_output=True,text=True).stdout
        o.append(any(int(m[1])==n for m in re.finditer(r':(\d+):\d+: \w+ +'+code,d)))
    return k,('fails' if e else 'clean'),o
with ThreadPoolExecutor(6) as e:L=list(e.map(f,X))
print(len(L),'other',sum(o is None for _,_,o in L),sorted({t for _,t,o in L if o is None})[:6])
for g in('dst','cfg','hlp'):
    for i,b in enumerate(sys.argv[1:]):
        fa=[k for k,t,o in L if o and k[:3]==g and t=='clean' and o[i]];mi=[k for k,t,o in L if o and k[:3]==g and t=='fails' and not o[i]]
        print(g,b,'of',sum(1 for k,t,o in L if o and k[:3]==g),'FALSE',len(fa),fa[:14],'MISSED',len(mi),mi[:14])
if len(sys.argv)>2:
    for i,b in enumerate(sys.argv[2:],1):print('LOST vs',b,[k for k,t,o in L if o and t=='fails' and o[i] and not o[0]][:20],'NEWFALSE',[k for k,t,o in L if o and t=='clean' and o[0] and not o[i]][:20])
