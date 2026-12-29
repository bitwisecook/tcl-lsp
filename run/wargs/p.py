# argument counts (E002/E003) when a name is imported, renamed, aliased, hidden or defined again: warn only where Tcl says "wrong # args"
import subprocess,itertools,sys,re,os
from concurrent.futures import ThreadPoolExecutor
D1='namespace eval m {namespace export f; proc f {a} {return m$a}}\n'
MOVE={'none':'','imp':'namespace import m::f\n','impren':'namespace import m::f\nrename f g\n','ren':'proc f {a} {return o$a}\nrename f g\n','renq':'proc f {a} {return o$a}\nrename ::f ::g\n','rencat':'proc f {a} {return o$a}\ncatch {rename f g}\n','impcat':'catch {namespace import m::f}\ncatch {rename f g}\n','del':'proc f {a} {return o$a}\nrename f {}\n','ali':'interp alias {} f {} m::f\n','aliren':'interp alias {} f {} m::f\nrename f g\n','forget':'namespace import m::f\nnamespace forget m::f\n','impfren':'namespace import m::f\nproc h {} {rename f g}\nh\n','imp2':'namespace import -force m::*\nrename f g\n','nsren':'namespace eval n {namespace import ::m::f; rename f g}\n','swap':'proc f {a} {return o$a}\nproc g {a b} {return p}\nrename f t; rename g f; rename t g\n'}
NEW={'no':'','p2':'proc f {a b} {return n$a$b}\n','p0':'proc f {} {return n}\n','args':'proc f args {return n}\n','opt':'proc f {a {b 1}} {return n$a$b}\n','ens':'namespace eval f {proc x {a} {return x$a}; namespace export x; namespace ensemble create}\n','pw':'proc f {a b} {return n[g $a]$b}\n','cl':'proc f {a b} {uplevel 1 [list g $a]}\n','if':'if {1} {proc f {a b} {return n$a$b}}\n','late':''}
CALL={'f1':'f 1','f2':'f 1 2','f0':'f','g1':'g 1','g2':'g 1 2','mf1':'m::f 1','mf2':'m::f 1 2','fx1':'f x 1','fx2':'f x 1 2'}
WH={'top':'%s','proc':'proc c {} {%s}\nc','ns':'namespace eval k {%s}','sub':'puts [%s]'}
P={}
for (m,mm),(n,nn),(c,cc),(w,ww) in itertools.product(MOVE.items(),NEW.items(),CALL.items(),WH.items()):
    P[f'{m}.{n}.{c}.{w}']=D1+mm+nn+ww%cc+'\n'+('proc f {a b c} {}\n' if n=='late' else '')
V=os.environ.get('V','8.6');I,N=map(int,sys.argv[1].split('/'));bins=sys.argv[2:];K=sorted(P)[I::N];os.makedirs('t',exist_ok=True)
for k in K:open(f't/{k}.tcl','w').write(P[k])
def tc(k):
    r=subprocess.run(['tclsh'+V,f't/{k}.tcl'],capture_output=True,text=True,timeout=20);return k,'wrong # args' in r.stderr,r.returncode!=0
with ThreadPoolExecutor(6) as e:T={k:(w,x) for k,w,x in e.map(tc,K)}
S={}
for b in bins:
    S[b]=set()
    def go(L):return subprocess.run(['nice','../../bin/tcl-'+b,'diag','--dialect','tcl'+V]+[f't/{k}.tcl' for k in L],capture_output=True,text=True).stdout
    with ThreadPoolExecutor(5) as e:
        for o in e.map(go,[K[i:i+60] for i in range(0,len(K),60)]):S[b]|=set(re.findall(r't/(\S+)\.tcl:\d+:\d+: \w+ +E00[23] ',o))
import collections
for b in bins:
    fa=[k for k in K if k in S[b] and not T[k][1]];mi=[k for k in K if T[k][0] and k not in S[b]]
    print(V,b,len(K),'FALSE',len(fa),collections.Counter('.'.join(k.split('.')[:2]) for k in fa).most_common(12),fa[:6],'MISSED',len(mi),collections.Counter(k.split('.')[0] for k in mi).most_common(8))
n=bins[0]
for o in bins[1:]:
    print('NEWFALSE vs',o,sorted(k for k in K if k in S[n]-S[o] and not T[k][1])[:15],'LOST',sorted(k for k in K if k in S[o]-S[n] and T[k][0])[:15])
