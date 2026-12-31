import subprocess,tempfile,os
B='/tmp/steward-sets/bin/';D=tempfile.mkdtemp(prefix='steward-b2')
W={'regexp':'regexp {(.)} $c -> r','regexp1':'regexp {.} $c r','regexpm':'regexp {(.)(.)} $c m q r','scan':'scan $c %c r','bscan':'binary scan $c a r','regsub':'regsub a $c b r','gets':'gets $f r','lassign':'lassign $c r','ifre':'if {![regexp {(.)} $c -> r]} {return}','ifre2':'if {[regexp {(.)} $c -> r]} {{R}}','catch':'catch {set x 1} r','sqlre':'set ok [regexp {(.)} $c -> r]'}
R={'putset':'puts [set r]','set':'set r','retset':'return [set r]','setset':'set z [set r]','lset':'lset r 0 x','incr':'incr r','strl':'puts [string length [set r]]','q':'puts "a[set r]"','if':'if {[set r] eq "a"} {puts y}','dollar':'puts $r','bracket':'puts [string length $r]','arr':'puts [lindex [set r] 0]','dictset':'puts [dict size [set r]]'}
import sys
from concurrent.futures import ThreadPoolExecutor as T
def one(j):
    w,r=j;a=W[w];s=a.replace('{R}',R[r]) if '{R}' in a else a+'\n '+R[r];f=f'{D}/{w}.{r}.tcl';open(f,'w').write('proc p {c f} {\n %s\n}\n'%s)
    return w,r,[ "W210" in subprocess.run([B+'tcl-'+b,'diag','--dialect','tcl8.6',f],capture_output=True,text=True).stdout for b in sys.argv[1:]]
for w,r,q in T(6).map(one,[(w,r) for w in W for r in R]):
    if any(q):print(w,r,dict(zip(sys.argv[1:],q)))
