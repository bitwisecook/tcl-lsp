# p.py V bins...: `[$e …]` in a substitution, where e is a widget path, an object, or something else that touches the caller's locals (Tk is faked, so that programs run in tclsh)
import subprocess,sys,collections,os
from concurrent.futures import ThreadPoolExecutor
V=sys.argv[1];B=sys.argv[2:]
FK='''namespace eval ttk {}
proc ttk::entry {w args} {proc ::$w {args} {%s}; return $w}
'''
BD={'plain':'return ok','wr':'upvar 1 n n; set n 77; return ok','rd':'upvar 1 n n; return $n'}
E={'wid':'set e [ttk::entry .e]','two':'set e [ttk::entry .e]; if {$f} {set e other}','arg':'set e $h','cat':'set e [ttk::entry .e]; append e x; catch {rename ::.e ::.ex}','re':'set e [ttk::entry .e]; proc ::.e args {upvar 1 n n; set n 99; return $n}','obj':'set e [K new]','lit':'set e other','loop':'foreach e [list [ttk::entry .e] other] {puts [$e configure]}','ren':'set e [ttk::entry .e]; rename ::.e ::.o; proc ::.e args {upvar 1 n n; return $n}'}
U={'puts':'puts [$e configure]','set':'set r [$e configure]; puts $r','if':'if {[$e configure] eq "ok"} {puts y} else {puts n}','dq':'puts "a[$e configure]b"','deep':'puts [string length [$e configure]]','st':'$e configure','ex':'puts [expr {[$e configure] eq "ok"}]'}
T={'proc':'proc p {f h} {\n set n 5\n %s\n %s\n set n 8\n puts $n\n}\np 1 other\np 0 other\n','top':'set f 1; set h other\nset n 5\n%s\n%s\nputs $n\nset n 8\nputs $n\n','use':'proc p {f h} {\n set n 5\n %s\n puts $n\n %s\n puts $n\n}\np 1 other\np 0 other\n'}
P={f'{b}.{e}.{u}.{t}':FK%BD[b]+'proc other args {upvar 1 n n; append n 1; return $n}\noo::class create K {method configure args {upvar 1 n n; set n 3; return $n}}\n'+T[t]%(E[e],U[u]) for b in BD for e in E for u in U for t in T}
K=sorted(P)
def run(f):
    r=subprocess.run(['tclsh'+V,f],capture_output=True,text=True,timeout=20,stdin=subprocess.DEVNULL);return r.returncode,r.stdout
def one(k):
    f=f't/{V}.{k}.tcl';open(f,'w').write(P[k]);o=run(f);R={}
    for b in B:
        x=subprocess.run(['../../bin/tcl-'+b,'opt','--profile','full','--dialect','tcl'+V,f],capture_output=True,text=True).stdout
        g=f'{f}.{b}';open(g,'w').write(x);R[b]=run(g)==o,x.strip()!=P[k].strip()
    return k,o,R
with ThreadPoolExecutor(6) as ex:X=list(ex.map(one,K))
print(V,len(K),'fail',sum(o[0]!=0 for k,o,R in X))
for b in B:
    w=[k for k,o,R in X if o[0]==0 and not R[b][0]];print(b,'wrong',len(w),'changed',sum(R[b][1] for k,o,R in X),*[dict(collections.Counter(k.split('.')[i] for k in w)) for i in range(4)],w[:5])
