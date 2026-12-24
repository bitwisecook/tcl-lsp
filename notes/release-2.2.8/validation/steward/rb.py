# taint set: builtins replaced by a file, nested scripts that write a tainted/clean variable; new vs old diag codes
import subprocess,sys,itertools,re,os
from concurrent.futures import ThreadPoolExecutor
D={'none':'','proc':'proc %c args {return kept}','procns':'namespace eval n {proc %c args {return kept}}','ren':'rename %c old_%c','renx':'set x %c; rename $x {}','ali':'interp alias {} %c {} list','dyn':'foreach q {a b} {proc $q args {}}'}
N={'eval':'[eval {set a 1}]','evalq':'[eval "set a 1"]','if':'[if 1 {set a 1}]','ife':'[if {$z} {set a 1} else {set a 2}]','while':'[while {$z} {set a 1; break}]','for':'[for {set a 1} {$z} {} {break}]','foreach':'[foreach a {1 2} {}]','switch':'[switch x {x {set a 1}}]','catch':'[catch {set a 1}]','subst':'[subst {[set a 1]}]','set':'[set a 1]','incr':'[incr a 0]','uplevel':'[uplevel 0 {set a 1}]','expr':'[expr {[set a 1]+1}]','time':'[time {set a 1} 1]','lassign':'[lassign {1 2} a]','scan':'[scan 5 %d a]','nse':'[namespace eval :: {set ::a 1}]','string':'[string length [set a 1]]'}
U={'puts':'puts $b','eval':'eval $b','exec':'exec $b','sql':'expr $b'}
P={'top':'gets stdin a; set z 1; set b %n$a; %u','pr':'proc p {} {gets stdin a; set z 1; set b %n$a; %u}\np','two':'gets stdin a; set z 1; set b %n; append b $a; %u'}
I=[(f'{n}.{d}.{c}.{u}.{p}',(D[d].replace('%c',c)+'\n' if D[d] else '')+P[p].replace('%n',N[n]).replace('%u',U[u])+'\n') for n in N for d in D for c in ({n if n in('eval','if','while','for','foreach','switch','catch','subst','set','incr','uplevel','expr','time','lassign','scan','string') else {'ife':'if','evalq':'eval','nse':'namespace'}[n],'set'} if d not in('none','dyn') else {'-'}) for u in U for p in P]
os.makedirs('rb',exist_ok=True)
def f(a):
    k,s=a;o=[];q=f'rb/{k}.tcl';open(q,'w').write(s)
    for b in sys.argv[2:]:
        r=subprocess.run(['../../bin/tcl-'+b,'diag',q],capture_output=True,text=True).stdout;o.append(' '.join(sorted(m[1] for m in re.finditer(r': \w+ +(T\d+|W1\d\d)',r))))
    return k,o
i,n=map(int,sys.argv[1].split('/'));I=I[i::n]
with ThreadPoolExecutor(6) as e:L=list(e.map(f,I))
c={}
for k,o in L:
    if o[0]!=o[1]:c.setdefault((k.split('.')[0],k.split('.')[1],k.split('.')[2],o[0],o[1]),[]).append(k)
print(len(L),'differ',sum(map(len,c.values())))
for k,v in sorted(c.items()):print(k,len(v),v[0])
