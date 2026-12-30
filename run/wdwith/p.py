# p.py V new old...: variables that `dict with` (and `dict update`) sets, read later or in scripts of the same statement; W210 on $a against tclsh's "no such variable"
import sys,subprocess,os,re,collections,itertools
from concurrent.futures import ThreadPoolExecutor
V,*B=sys.argv[1:];os.makedirs('t',exist_ok=True)
D={'lit':'set d {a 1 b 2}','lit0':'set d {b 2}','arg':'','cre':'set d [dict create a 1]','cre0':'set d [dict create b 1]','set':'set d {}; dict set d a 1','uns':'set d {a 1 b 2}; dict unset d a','nest':'set d {a 1}; set d {n {a 1}}'}
W={'e':'dict with d {}','b':'dict with d {set z 1}','r':'dict with d {puts $a}','rn':'dict with d {puts [list [string length $a]]}','rif':'dict with d {if {$b > 0} {puts $a}}','rc':'dict with d {catch {puts $a} m; puts $m}','rex':'dict with d {puts [expr {[string length $a] + 1}]}',
'u':'dict with d {unset a}','un':'dict with d {unset -nocomplain a}','n':'catch {dict with d n {}}','c':'catch {dict with d {}}','cb':'set r [catch {dict with d {}}]','if':'if {[clock seconds] > 0} {dict with d {}}','if0':'if {[clock seconds] < 0} {dict with d {}}','fe':'foreach i {1 2} {dict with d {}}','fe0':'foreach i {} {dict with d {}}','upd':'dict update d a a {}','upd2':'dict update d b a {}','updr':'dict update d a a {puts $a}','br':'set r [dict with d {set b}]','brr':'set r [dict with d {set a}]','ev':'eval {dict with d {}}','no':'set z 1','w2':'dict with d {dict with d {}}','two':'if {[dict with d {set b}] > 0} {puts $a}','twox':'puts [list [dict with d {set b}] $a]','twoe':'if {[dict with d {set b}] > 0 && $a} {puts y}','sem':'dict with d {}; puts $a; unset a'}
A={'':'','u':'unset -nocomplain a','uu':'catch {unset a}','s':'set a 5','d':'set d {}','i':'if {[info exists a]} {puts y}'}
R={'p':'puts $a','n':'puts [string length $a]','l':'puts [list [string length [string index $a 0]]]','i':'if {[string length $a] > 0} {puts $a}','c':'catch {puts $a} m; puts $m','e':'puts [expr {$a + [string length $a]}]'}
F={'proc':'proc p {d} {\n%s\n}\np {a 7 b 8}\n','proc0':'proc p {d} {\n%s\n}\np {b 8}\n','top':'set d {a 7 b 8}\n%s\n','unp':'proc p {d} {\n%s\nunset a\n}\np {a 7 b 8}\n'}
P={}
for (f,t),(d,x),(w,y),(a,z),(r,q) in itertools.product(F.items(),D.items(),W.items(),A.items(),R.items()):
    P['.'.join((f,d,w,a or '-',r))]=t%'\n'.join(s for s in(x,y,z,q) if s)
i,n=map(int,os.environ.get('SHARE','1/8').split('/'));K=sorted(P)[i-1::n]
for k in K:open(f't/{V}.{k}.tcl','w').write(P[k])
def tc(k):
    r=subprocess.run(['tclsh'+V,f't/{V}.{k}.tcl'],capture_output=True,text=True,timeout=20,stdin=subprocess.DEVNULL);o=r.stdout+r.stderr
    return k,'raises' if 'can\'t read "a": no such' in o else 'runs' if r.returncode==0 else 'other'
T={}
with ThreadPoolExecutor(5) as e:T=dict(e.map(tc,K))
G={}
for b in B:
    G[b]=set()
    def go(L):
        r=subprocess.run(['../../bin/tcl-'+b,'diag','--dialect','tcl'+V]+[f't/{V}.{k}.tcl' for k in L],capture_output=True,text=True);assert 'diagnostics=' in r.stderr;return r.stdout
    with ThreadPoolExecutor(4) as e:
        for o in e.map(go,[K[j:j+100] for j in range(0,len(K),100)]):G[b]|=set(re.findall(r"t/"+re.escape(V)+r"\.(\S+?)\.tcl:\d+:\d+: \w+ +W210 +Variable 'a'",o))
q=lambda l,i:dict(collections.Counter(k.split('.')[i] for k in l).most_common(12))
print(V,len(K),dict(collections.Counter(T.values())))
for b in B:print(b,'false',sum(T[k]=='runs' for k in G[b]),'silent',sum(T[k]=='raises' and k not in G[b] for k in K))
for o in B[1:]:
    for t in('raises','runs'):
        for s,x,y in(('LOST',o,B[0]),('NEW',B[0],o)):l=sorted(k for k in G[x]-G[y] if T[k]==t);print('vs',o,t,s,len(l),*[q(l,j) for j in range(5)],l[:6])
