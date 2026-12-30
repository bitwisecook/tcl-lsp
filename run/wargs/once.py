# once.py V bins...: a rename or import that a procedure does, called in many ways; E002/E003 only where tclsh says wrong # args
import subprocess,itertools,sys,re,os,collections
from concurrent.futures import ThreadPoolExecutor
H={'ren':'rename f g','renc':'catch {rename f g}','late':'if {[info commands zz] eq ""} {return}; rename f g','fail':'error x; rename f g','ret':'return; rename f g','cat':'catch {error x; rename f g}','if1':'if {$::on} {rename f g}','arg':'if {[llength $args]} {rename f g}','two':'rename f g; proc f {a b c} {return 3}','q':'rename ::f ::g','up':'uplevel #0 {rename f g}'}
C={'top':'h','if1':'if {1} {h}','if0':'if {0} {h}','ifv':'if {$::off} {h}','ifo':'if {$::on} {h}','cf':'catch {error y; h}','c':'catch h','cc':'catch {h; error z}','l0':'foreach i {} {h}','l1':'foreach i {1} {h}','l2':'foreach i {1 2} {catch h}','w0':'while {$::off} {h}','for0':'for {set i 5} {$i<3} {incr i} {h}','sub':'proc k {} {h}\nk','subn':'proc k {} {h}','sub2':'proc k {} {if {$::off} {h}}\nk','ev':'eval h','v':'set c h; $c','un':'','ap':'apply {{} {h}}','ae':'after 100000 h','al':'interp alias {} j {} h\nj','sw':'switch $::on {0 {h}}','a':'h 1','two':'catch h\ncatch h','par':'puts [h][list]','ns':'namespace eval q {h}','trc':'proc tr args {h}\nset z 1\ntrace add variable z write tr','trw':'proc tr args {h}\nset z 1\ntrace add variable z write tr\nset z 2'}
N={'':'','n2':'catch {proc f {a b} {return 2}}'}
U={'g1':'g 1','g2':'g 1 2','f1':'f 1','f2':'f 1 2','f3':'f 1 2 3'}
P={f'{h}.{c}.{n or "o"}.{u}':f'set on 1; set off 0\nproc f {{a}} {{return 1}}\nproc h args {{{hh}}}\n{cc}\n{nn}\nputs [{uu}]\n' for (h,hh),(c,cc),(n,nn),(u,uu) in itertools.product(H.items(),C.items(),N.items(),U.items())}
V=sys.argv[1];K=sorted(P);os.makedirs('to',exist_ok=True)
for k in K:open(f'to/{k}.tcl','w').write(P[k])
def tc(k):
    r=subprocess.run(['tclsh'+V,f'to/{k}.tcl'],capture_output=True,text=True,timeout=20,stdin=subprocess.DEVNULL);return k,('wrong # args: should be "'+k.split('.')[3][0] in r.stderr),r.returncode!=0
with ThreadPoolExecutor(6) as e:T={k:(w,x) for k,w,x in e.map(tc,K)}
S={}
for b in sys.argv[2:]:
    S[b]=set()
    def go(L):return subprocess.run(['nice','../../bin/tcl-'+b,'diag','--dialect','tcl'+V]+[f'to/{k}.tcl' for k in L],capture_output=True,text=True).stdout
    with ThreadPoolExecutor(5) as e:
        for o in e.map(go,[K[i:i+60] for i in range(0,len(K),60)]):S[b]|=set(re.findall(r'to/(\S+)\.tcl:\d+:\d+: \w+ +E00[23] ',o))
    fa=[k for k in K if k in S[b] and not T[k][1]];mi=[k for k in K if T[k][0] and k not in S[b]]
    print(V,b,len(K),'FALSE',len(fa),collections.Counter('.'.join(k.split('.')[:2]) for k in fa).most_common(40),fa[:6],'MISSED',len(mi),'of',sum(w for w,x in T.values()))
n=sys.argv[2]
for o in sys.argv[3:]:
    x=sorted(k for k in S[n]-S[o] if not T[k][1]);y=sorted(k for k in S[o]-S[n] if T[k][0]);print('vs',o,'NEWFALSE',len(x),x[:20],'LOST',len(y),y[:20])
