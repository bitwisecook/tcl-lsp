import itertools,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
S='/tmp/claude-0/s/431848719114/scratchpad/'
L=['upvar 0 ::n m','upvar #0 n m','upvar #0 ::n m','namespace upvar :: n m','global n; upvar 0 n m','upvar 0 n n; upvar 0 ::n m','variable ::n; upvar 0 n m']
B=['set m 77','incr m','append m 7','lappend m 7','unset m','set q $m; return $q','set m 7; error x']
C=['f','catch {f}','set z [f]','if {[f] > 3} {puts y}','puts [expr {[f]+1}]','if {[catch {f}]} {puts c}','if {[catch {f} e]} {puts c}','set rc [catch {f} e]','g','set rc [catch {g} e]','while {[catch {f}]} {break}','puts [catch {f} e]$e','eval {f}','puts [eval {f}]']
F=['set n 41\n{c}\nputs $n\nset n 3\nputs $n\n','proc p {{}} {{global n; set n 41; {c}; puts $n; set n 3; puts $n}}\np\nputs $n\n']
P=['proc f {} {%s; %s}\nproc g {} {f}\n'%(l,b)+f.format(c=c) for l,b,c,f in itertools.product(L,B,C,F)]
b=sys.argv[1]
for v in sys.argv[2].split(','):
    def one(i):
        o=subprocess.run([S+'bin/'+b,'opt','--profile','full','--dialect','tcl'+v,'-'],input=P[i],capture_output=True,text=True).stdout
        t=lambda s:(lambda r:(r.stdout,r.returncode))(subprocess.run([S+'pin/tclsh'+v],input=s,capture_output=True,text=True))
        assert 'puts' in o
        return i,t(P[i])!=t(o)
    with ThreadPoolExecutor(3) as e: bad=[i for i,x in e.map(one,range(len(P))) if x]
    print(b,v,len(P),'wrong',len(bad),flush=True)
    from collections import Counter
    print(Counter(P[i].split('{} {')[1].split('; ')[0] for i in bad),Counter(P[i].split('\n')[3] if 'proc p' not in P[i] else 'proc' for i in bad))
