# p.py V new old...: a command that may leave its output variable unset, inside brackets and nested scripts; W210 against tclsh
import subprocess,sys,re,collections,os
from concurrent.futures import ThreadPoolExecutor
V=sys.argv[1];B=sys.argv[2:]
C={'scan':'scan $s %d a','scanx':'scan x %d a','scan2':'scan 1x %d%d b a','re':'regexp {(z)} $s m a','rel':'regexp {(z)} y m a','rs':'regsub z $s y a','bs':'binary scan $s I a','bsx':'binary scan x I a','gets':'gets stdin a','catch':'catch {error x} a','ct2':'catch {set q 1} q a','lass':'lassign $s a','lassx':'lassign {} a','dw':'dict with d {}','dwx':'dict with e {}','fe':'foreach a {} {}','fev':'foreach a $z {}','fes':'foreach i {} {set a 1}','fe1':'foreach a {1} {}','if0':'if {0} {set a 1}','ifc':'if {$c} {set a 1}','ifb':'if {$c} {set a 1} else {set a 2}','sw':'switch $c {1 {set a 1}}','wh':'while {$c>1} {set a 1}','cset':'catch {error x; set a 1}','cset2':'catch {set a 1; error x}','set':'set a 1','app':'append a 1','du':'dict update d k a {}','duz':'dict update d nk a {}','uns':'unset -nocomplain a','info':'info exists a','up':'maybe a','ups':'sure a','try':'try {error x} on error a {}','try2':'try {set q 1} on error a {}','lm':'lmap a {} {}','inc':'incr a','read':'info default maybe v a','ig':'if {[scan x %d a]} {}','file':'file stat / a'}
W={'pl':'%s','set':'set r [%s]','if1':'set r [if 1 {%s}]','ev':'set r [eval {%s}]','evb':'eval {%s}','cat':'set r [catch {%s}]','ct':'catch {%s}','dbl':'set r [if 1 {if 1 {%s}}]','two':'set r [if 1 {set q 1; %s}]','arg':'list [%s]','str':'set r "x[%s]"','ex':'set r [expr {[%s] ne "q"}]','tm':'time {%s}','ret':'if {[%s] eq "zz"} {}'}
U={'r':'puts $a','g':'if {$c} {puts $a}'}
P={f'{c}.{w}.{u}':'proc maybe {v} {upvar 1 $v x; if {[clock seconds] < 0} {set x 1}; return 1}\nproc sure {v} {upvar 1 $v x; set x 1}\nproc p {s c z d e} {\n  '+W[w]%C[c]+'\n  '+U[u]+'\n}\np q 1 {} {k 1 a 2} {}\n' for c in C for w in W for u in U}
os.makedirs('t',exist_ok=True);K=sorted(P)
for k in K:open(f't/{k}.tcl','w').write(P[k])
def tc(k):
    r=subprocess.run(['tclsh'+V,f't/{k}.tcl'],capture_output=True,text=True,timeout=20,stdin=subprocess.DEVNULL);e=r.stderr.split('\n')[0]
    return k,'raises' if e.startswith('can\'t read "a"') else 'runs' if r.returncode==0 else 'other'
with ThreadPoolExecutor(6) as e:T=dict(e.map(tc,K))
S={}
for b in B:
    S[b]=set()
    def go(L):return subprocess.run(['../../bin/tcl-'+b,'diag','--dialect','tcl'+V]+[f't/{k}.tcl' for k in L],capture_output=True,text=True).stdout
    with ThreadPoolExecutor(4) as e:
        for o in e.map(go,[K[i:i+80] for i in range(0,len(K),80)]):S[b]|={k for k,l in re.findall(r"/t/([^/]+?)\.tcl:(\d+):\d+: \w+ +W210 +Variable 'a'",o) if l=='5'}
    sil=[k for k in K if T[k]=='raises' and k not in S[b]];fa=[k for k in K if T[k]=='runs' and k in S[b]]
    print(V,b,len(K),collections.Counter(T.values()),'warned while running',len(fa),dict(collections.Counter(k.split('.')[0] for k in fa)),'silent on raise',len(sil),dict(collections.Counter(k.split('.')[0] for k in sil)))
n=B[0]
for o in B[1:]:
    l=sorted(k for k in S[o]-S[n]);a=sorted(S[n]-S[o])
    print('vs',o,'LOST',len(l),dict(collections.Counter((T[k],k.split('.')[0]) for k in l)),'NEW',len(a),dict(collections.Counter((T[k],k.split('.')[0]) for k in a)))
