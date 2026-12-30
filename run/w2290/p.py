# p.py V new old...: helpers that set variables in the caller through uplevel/upvar lists, with guards around them; W210/W213 against tclsh
import subprocess,sys,re,collections,os
from concurrent.futures import ThreadPoolExecutor
V=sys.argv[1];B=sys.argv[2:]
H={'ulf':'proc h {f v} {uplevel 1 [list set $f $v]}','ulff':'proc h {f v} {uplevel 1 [list set from $f]}','ulx':'proc h {f v} {uplevel 1 [list unset -nocomplain $f]}','ulu':'proc h {f v} {uplevel 1 [list unset -nocomplain from]}','uls':'proc h {f v} {uplevel 1 "set $f [list $v]"}','up':'proc h {f v} {upvar 1 $f x; set x $v}','upu':'proc h {f v} {upvar 1 $f x; unset -nocomplain x}','upif':'proc h {f v} {upvar 1 $f x; if {$v > 5} {set x $v}}','inf':'proc h {f v} {uplevel 1 [list info exists $f]}','ev':'proc h {args} {eval set $args}','evu':'proc h {args} {uplevel 1 set $args}','exp':'proc h {args} {uplevel 1 [list set {*}$args]}','two':'proc h {f v} {k $f $v}\nproc k {f v} {uplevel 2 [list set $f $v]}','la':'proc h {f v} {uplevel 1 [list lappend $f $v]}','arr':'proc h {f v} {uplevel 1 [list array set $f [list a $v]]}','hd':'proc h {f v} {set c set; $c $f $v}','uv':'proc h {f v} {uplevel 1 [list upvar 0 zz $f]}','src':'proc h {f v} {uplevel 1 $f $v}'}
C={'d':'h data 1','fr':'h from 1','o':'h other 1','vn':'set n data; h $n 1','c':'catch {h data 1}','if':'if {$i} {h data 1}','lp':'foreach q {1 2} {h data $q}','br':'set r [h data 1]','sw':'switch $i {1 {h data 1} default {set data 2}}','nil':'list'}
G={'none':'','ie':'if {![info exists data]} {return none}','ieg':'if {[info exists data]} {puts pre}','set':'set data 0','un':'set data 0; unset data','iee':'if {![info exists data]} {error zz}'}
P={}
for g in G:
  for c in C:
    for h in H:
      for o in 'ab':
        P[f'{o}.{g}.{c}.{h}']=H[h]+'\nproc p {i {data1 0}} {\n  '+(G[g]+'\n  '+C[c] if o=='a' else C[c]+'\n  '+G[g])+'\n  puts $data\n}\np 1\n'
os.makedirs('t',exist_ok=True);K=sorted(P)
for k in K:open(f't/{k}.tcl','w').write(P[k])
def tc(k):
    r=subprocess.run(['tclsh'+V,f't/{k}.tcl'],capture_output=True,text=True,timeout=20,stdin=subprocess.DEVNULL);e=r.stderr.split('\n')[0]
    return k,'raises' if e.startswith('can\'t read "data"') else 'runs' if r.returncode==0 else 'other'
with ThreadPoolExecutor(6) as e:T=dict(e.map(tc,K))
S={}
for b in B:
    S[b]=set()
    def go(L):return subprocess.run(['../../bin/tcl-'+b,'diag','--dialect','tcl'+V]+[f't/{k}.tcl' for k in L],capture_output=True,text=True).stdout
    with ThreadPoolExecutor(4) as e:
        for o in e.map(go,[K[i:i+80] for i in range(0,len(K),80)]):S[b]|=set(re.findall(r"/t/([^/]+?)\.tcl:\d+:\d+: \w+ +W210 +Variable 'data'",o))
    sil=[k for k in K if T[k]=='raises' and k not in S[b]];fa=[k for k in K if T[k]=='runs' and k in S[b]];f=lambda l:dict(collections.Counter(k.split('.')[3] for k in l))
    print(V,b,len(K),dict(collections.Counter(T.values())),'false',len(fa),f(fa),'silent',len(sil),f(sil))
n=B[0]
for o in B[1:]:
    for t,l in(('LOST',S[o]-S[n]),('NEW',S[n]-S[o])):
        for w in('raises','runs','other'):
            x=sorted(k for k in l if T[k]==w)
            if x:print('vs',o,t,w,len(x),dict(collections.Counter(k.split('.')[3] for k in x)),x[:6])
