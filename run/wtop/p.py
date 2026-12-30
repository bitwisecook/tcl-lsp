# p.py V bins...: a read of a never-set or only-later-set variable after a statement that runs a nested script; at top level, in a proc, in a namespace. true = C raises "no such variable"
import sys,subprocess,os
from concurrent.futures import ThreadPoolExecutor
V,*B=sys.argv[1:];os.makedirs('t',exist_ok=True)
IN={'puts':'puts hi','set1':'set x 1','seta':'set a 1','setg':'set ::a 1','glob':'global a; set a 1','var':'variable a 1','two':'set x 1; set y 2','if':'if {1} {set x 1}','err':'error no','un':'unset -nocomplain a','cmt':'# nothing','emp':'','upv':'upvar 0 b a','cb':'set $n 1'}
ST={'none':'{}','up0':'uplevel #0 {{{}}}','up1':'uplevel 1 {{{}}}','ns':'namespace eval q {{{}}}','nsg':'namespace eval :: {{{}}}','inq':'namespace eval q {{}}\nnamespace inscope q {{{}}}','ev':'eval {{{}}}','cat':'catch {{{}}}','catv':'catch {{{}}} m','catup':'catch {{uplevel #0 {{{}}}}}','catns':'catch {{namespace eval q {{{}}}}}','af':'after 0 {{{}}}','ap':'apply {{{{}} {{{}}}}}','time':'time {{{}}}','fe':'foreach i {{1 2}} {{{}}}','if':'if {{$argc >= 0}} {{{}}}','ups':'set s {{{}}}\nuplevel #0 $s','nss':'namespace eval q {{\n proc p {{}} {{return 1}}\n {}\n}}'}
if V=='8.4':ST.pop('ap')
RD={'puts':'puts $a','cond':'if {$argc > 5} {puts $a}\nputs $a','incr2':'set c [string length $a]','late':'puts $a\nset a 1','ex':'puts [expr {$a + 1}]'}
WR={'top':'%s','proc':'proc p {} {global argc\n%s\n}\np','nsp':'namespace eval n {variable argc 0\n%s\n}'}
P={}
for w in WR:
    for s in ST:
        for i in IN:
            for r in RD:P[f'{w}.{s}.{i}.{r}']='set n a\n'+WR[w]%(ST[s].format(IN[i])+'\n'+RD[r])+'\n'
def one(k):
    f=f't/{V}.{k}.tcl';open(f,'w').write(P[k]);r=subprocess.run(['tclsh'+V,f],capture_output=True,text=True,timeout=20,stdin=subprocess.DEVNULL)
    t='raises' if '"a": no such variable' in r.stderr else 'runs' if r.returncode==0 else 'other';R={}
    for b in B:
        d=subprocess.run(['../../bin/tcl-'+b,'diag','--dialect','tcl'+V,f],capture_output=True,text=True).stdout;R[b]="W210     Variable 'a'" in d
    return k,t,R
with ThreadPoolExecutor(7) as e:X=list(e.map(one,P))
def grp(l,i):
    c={}
    for k in l:c[k.split('.')[i]]=c.get(k.split('.')[i],0)+1
    return c
print(V,len(X),{t:sum(x[1]==t for x in X) for t in('raises','runs','other')})
for b in B:
    f=[k for k,t,R in X if t=='runs' and R[b]];m=[k for k,t,R in X if t=='raises' and not R[b]];print(b,'false',len(f),grp(f,1),grp(f,2),'silent',len(m),grp(m,1))
for o in B[1:]:
    for t in('raises','runs'):
        l=[k for k,q,R in X if q==t and R[o] and not R[B[0]]];n=[k for k,q,R in X if q==t and R[B[0]] and not R[o]]
        print('vs',o,t,'LOST',len(l),grp(l,0),grp(l,1),grp(l,2),l[:4],'NEW',len(n),grp(n,1),grp(n,2),n[:4])
