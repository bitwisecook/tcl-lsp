# python3 var.py SEED N RUNS LIMIT CMD BUILD... : variations of the smallest hanging program
import random,sys,os,subprocess,collections,itertools
from concurrent.futures import ThreadPoolExecutor
SEED,N,RUNS=map(int,sys.argv[1:4]);L=float(sys.argv[4]);CMD=sys.argv[5];B=sys.argv[6:];R=random.Random(SEED);T='/tmp/r/hang/vr';os.makedirs(T,exist_ok=True)
A=['foreach b {1 2} {}','foreach b {/a x} {}','set b /tmp','set b 5','lassign {1 2} b c','foreach {b c} {1 2 3 4} {set d $b}','if {$q} {set b 1} else {set b /x}','while {$q} {set b /tmp}','foreach b {1 2} {set b /x$b}','incr b','foreach b $s {}','']
M=['for {} {} {} {}','for {} {} {} {}','for {} {} {} {}','while {} {}','while {$q} {}','while {1} {if {$q} break}','for {} {$b} {} {}','foreach x {1 2} {}','for {} {} {} {set b $c}','foo','']
P=['while {} {%s}','while {} {%s}','while {$q} {%s}','while {$b < 5} {%s}','for {} {} {} {%s}','foreach i {1 2} {%s}','for {set i 0} {$i < 2} {incr i} {%s}','while {} {while {} {%s}}','while {} {%s; continue}','while {} {if {$q} {%s}}']
W=['catch {%s; puts "$a"} m','catch {%s; puts "$a"} m','catch {%s}','catch {%s; foo}','eval {%s; puts "$a"}','uplevel 0 {%s; puts "$a"}','try {%s; puts "$a"} on error {} {}','try {%s} finally {puts "$a"}','if {$q} {%s}','switch $q {1 {%s} 2 {puts "$a"}}','namespace eval :: {%s; puts "$a"}','time {%s; puts "$a"}','dict for {k v} $d {%s}','%s','catch {catch {%s; puts "$a"}; puts y}','eval {catch {%s; puts "$a"}}','catch {foo; %s; puts "$a"} b','if {[catch {%s; puts "$a"}]} {set b 1}','lmap i {1 2} {%s}','set r [%s]','subst {[%s]}']
O=['incr b 2','incr b','set b 5','set b /tmp','append b x','append b /','lappend b x','set b $b','set b [expr {$b+1}]','set b [list $b]','set b [file normalize $b]','set c $b; set b $c','set b $c; set c $b','lset b 0 x','unset b','set b [incr b]','dict set b a 1','regsub a $b / b','set b [string range $b 1 end]','set c $b; set b $a; set a $c']
Q=[x+y for x in('','foo; ','foo; ','bar $b; ','eval $a; ','unset -nocomplain z; ') for y in('','set a [expr $a+2]; ','append a [join {a b} -]; ','set a /tmp; ','set a 5; append a x; ','append a [join {} -]; ','append a /x; ','set a $b; ','set a [file normalize $a]; ','set a "x$a"; ')]
S=['','','; incr i','; foo','; set a $b','; incr a']
E=['if [_] {\n%s\n}; if [_] {}','if [_] {\n%s\n}; if [_] {}','if [_] {\n%s\n}\nif [_] {}','%s','proc p {q s d c} {\n%s\n}','if {$q} {\n%s\n}','if [_] {\n%s\n}; if [_] {eval $b}']
F=[];X=[]
for i in range(N):
    p=[R.choice(E),R.choice(A),R.choice(M),R.choice(P),R.choice(Q)+R.choice(W)+R.choice(S),R.choice(O)];t=p[0].replace('%s','\n'.join([p[1],p[2],p[3].replace('%s',p[4].replace('%s',p[5]))]))
    f=f'{T}/{SEED}.{i}.tcl';open(f,'w').write(t+'\n');F.append(f);X.append(p)
def run(a):
    b,i=a
    try:subprocess.run(['/home/user/bin/tcl-'+b,*CMD.split(),'--dialect','tcl8.6',F[i]],capture_output=True,timeout=L);return i,0
    except subprocess.TimeoutExpired:return i,1
for b in B:
    with ThreadPoolExecutor(4) as e:c=collections.Counter(f for f,h in e.map(run,[(b,f) for f in range(N) for _ in range(RUNS)]) if h)
    print(b,CMD,'programs',N,'runs',N*RUNS,'hung programs',len(c),'runs',sum(c.values()),[(k,X[k]) for k,_ in c.most_common(4)],flush=True)
    if c:print('   by',[collections.Counter(X[k][j] for k in c).most_common(6) for j in range(6)])
