# p.py V new old...: scripts nested in other frames (uplevel #0, namespace eval, apply, proc, catch); one or two of them before a read; W210 of $a on the read line against tclsh's "no such variable"
import sys,subprocess,os,re,collections,itertools
from concurrent.futures import ThreadPoolExecutor
V,*B=sys.argv[1:];v=float(V);os.makedirs('t',exist_ok=True)
S={'n':'','h':'puts hi','sx':'set x 1','sa':'set a 1','ga':'set ::a 1','va':'variable a 1','ua':'catch {unset a}','ca':'catch {set a 1; error x}','ea':'catch {error x; set a 1}','ia':'if {[clock seconds] < 0} {set a 1}','fa':'foreach a {} {}','la':'lappend a 1','ha':'hset','hp':'hput a','hq':'hput x','nu':'uplevel #0 {set a 1}','nq':'namespace eval r {set a 1}','ng':'namespace eval :: {set a 1}','uq':'uplevel #0 {set x 1}','in':'info exists a','sc':'scan 5 %d a','sn':'scan z %d a'}
W={'u0':'uplevel #0 {%s}','u0s':'uplevel #0 set zz [list {%s}]','q':'namespace eval q {%s}','g':'namespace eval :: {%s}','cu':'catch {uplevel #0 {%s}}','iu':'if {1} {uplevel #0 {%s}}','su':'set r [uplevel #0 {%s}]','cq':'if {[catch {namespace eval q {%s}}]} {puts c}','fq':'foreach i {1 2} {namespace eval q {%s}}','e':'eval {%s}','qi':'namespace eval q {}; namespace inscope q {%s}','pq':'namespace eval q {proc z {} {%s}}','pz':'proc z {} {%s}; z'}
if v>=8.5:W['ap']='apply {{} {%s}}';W['ag']='apply {{} {uplevel #0 {%s}}}'
F={'top':'%s\n%s','proc':'proc p {} {\n%s\n%s\n}\np','ns':'namespace eval n {\n%s\n%s\n}','tst':'package require tcltest\n::tcltest::test t d -body {\n%s\n%s\n} -result {}'}
R={'p':'puts $a','x':'puts [expr {$a eq "k"}]','c':'if {[info exists zz]} {puts $a}\nputs $a'}
PRE='proc hset {} {set a 1}\nproc hput {n} {upvar 1 $n q; set q 1}\n';P={}
for (f,t),(w,x),(s,y),(r,z) in itertools.product(F.items(),W.items(),S.items(),R.items()):
    if '}' in y and w=='u0s':continue
    P[f'1.{f}.{w}.{s}.{r}']=PRE+t%(x%y,z)+'\n'
keys=list(itertools.product(W,S))
for i,((w1,s1),(w2,s2)) in enumerate(zip(keys*7,[keys[(j*37+11)%len(keys)] for j in range(len(keys)*7)])):
    f=list(F)[i%4 if i%4<3 else 0];P[f'2.{f}.{w1}-{w2}.{s1}-{s2}.{i}']=PRE+F[f]%((W[w1]%S[s1])+'\n'+(W[w2]%S[s2]),'puts $a')+'\n'
i,n=map(int,os.environ.get('SHARE','1/1').split('/'));K=sorted(P)[i-1::n]
for k in K:open(f't/{V}.{k}.tcl','w').write(P[k])
def tc(k):
    r=subprocess.run(['tclsh'+V,f't/{V}.{k}.tcl'],capture_output=True,text=True,timeout=20,stdin=subprocess.DEVNULL);o=r.stdout+r.stderr
    return k,'raises' if '"a": no such variable' in o else 'runs' if r.returncode==0 and '==== t' not in o else 'other'
with ThreadPoolExecutor(5) as e:T=dict(e.map(tc,K))
D={}
for b in B:
    D[b]=set()
    def go(L):
        r=subprocess.run(['../../bin/tcl-'+b,'diag','--dialect','tcl'+V]+[f't/{V}.{k}.tcl' for k in L],capture_output=True,text=True);assert 'diagnostics=' in r.stderr,r.stderr[:300];return r.stdout
    with ThreadPoolExecutor(4) as e:
        for o in e.map(go,[K[i:i+80] for i in range(0,len(K),80)]):D[b]|=set(re.findall(r"t/"+re.escape(V)+r"\.(\S+?)\.tcl:\d+:\d+: \w+ +W210 +Variable 'a'",o))
g=lambda l:dict(collections.Counter('.'.join(k.split('.')[:3]) for k in l).most_common(25))
print(V,len(K),dict(collections.Counter(T.values())))
for b in B:
    f=[k for k in K if T[k]=='runs' and k in D[b]];s=[k for k in K if T[k]=='raises' and k not in D[b]];print(b,'false',len(f),'silent',len(s))
n=B[0]
for o in B[1:]:
    for t in('raises','runs','other'):
        l=[k for k in K if T[k]==t and k in D[o]-D[n]];x=[k for k in K if T[k]==t and k in D[n]-D[o]]
        print('vs',o,t,'LOST',len(l),g(l),l[:12],'NEW',len(x),g(x),x[:12])
