"""wdyn: W210 around scripts known only at run time (#3724): SEED=1 N=400 python3 p.py 8.6 NEW OLD
One read of x per program. Each program runs in tclsh with every c, d in 0 1 and the script s = {set x 1}: the read fail always, for some c and d, or never (false).
LOST of `always` and NEW of `false` must be 0. `some`: another path may run the script and set x; every build is silent on the simple forms of that."""
import random,sys,os,re,subprocess,collections
from concurrent.futures import ThreadPoolExecutor
V=sys.argv[1];B=sys.argv[2:4];R=random.Random(int(os.environ.get('SEED','1')));N=int(os.environ.get('N','400'))
DYN=['eval $s','uplevel 0 $s','if {$c} $s','if {1} $s','{*}$s','catch $s','foreach q {1} $s','eval $s; set z 1','while {$c} {eval $s; break}','if {$c} {eval $s} else {eval $s}','try $s','switch $c 0 $s 1 $s','catch {eval $s}','if {[catch $s]} {set z 2}','for {set j 0} {$j<1} {incr j} $s','namespace eval :: {}; eval $s']
OTH=['unset -nocomplain x','catch {unset x}','unset -nocomplain x y','set y 1','if {$c} {unset -nocomplain x}','if {$d} {set x 5}','set x 3','if {$c} {set x 2}','incr z','array unset x','if {$d} {unset -nocomplain x} else {set y 2}','catch {set x 4}']
if os.environ.get('LST'): # scripts built by list, linsert, concat or format: most cannot set x (#3724)
    DYN=['if {[catch [list puts $c] m]} {puts $m}','catch [list puts $c]','eval [list puts $c]','uplevel 0 [list incr z]','if {$c} [list incr z]','if {1} [list puts $c]','while {[catch [list error $c]]} {incr z; break}','foreach q {1 2} {eval [list puts $q]}','foreach q {1 2} [list puts $c]',
      'eval [list set x 1]','eval [list set z 1]','if {$c} [list set x 1]','catch [list unset -nocomplain x]','eval [list if {$c} {set x 1}]','eval [list if $c [list set x 3]]','catch [linsert {a b} 0 list] z','eval [concat puts $c]','eval [format {incr %s} z]','{*}[list puts $c]','{*}[list set x 1]',
      'set z [catch [list puts $c]]','try [list puts $c]','try [list set x 1] on error m {set z 2}','switch $c 0 [list puts $c] 1 [list set x 1]','time [list incr z]','if {[catch {eval [list puts $c]} m]} {puts $m}','while {[incr z]<3} [list puts $c]','for {set i 0} {$i<2} {incr i} [list puts $c]','if {[llength [list puts $c]]} {incr z}','set q [list set x 1]; eval $q','set q [list puts $c]; eval $q','catch [list $s]','if {[catch [list eval $s] m]} {puts $m}']
def block(depth,need):
    """need: this block must hold the read"""
    k=R.randint(1,4);pos=R.randrange(k) if need else -1;o=[]
    for i in range(k):
        if i==pos:
            if depth and R.random()<.5:o.append(wrap(block(depth-1,True)))
            else:o.append('puts $x')
        elif depth and R.random()<.2:o.append(wrap(block(depth-1,False)))
        else:o.append(R.choice(DYN) if R.random()<.45 else R.choice(OTH))
    return o
def wrap(b):
    b='; '.join(x if '\n' not in x else x for x in b).replace('\n','\n  ')
    return R.choice(['foreach i {1 2} {\n  %s\n}','for {set i 0} {$i<2} {incr i} {\n  %s\n}','if {$c} {\n  %s\n}','if {$d} {\n  %s\n} else {set z 3}','while {[incr w] < 3} {\n  %s\n}','foreach i {1 2 3} {\n  if {$i==2} continue\n  %s\n}','if {$c} {set z 4} else {\n  %s\n}'])%b
def prog(i):
    b='\n'.join(block(2,True))
    if os.environ.get('TST'):
        t='tcltest::test t%d d %%s-body {\n%%s\nlist\n} -result {}\n'
        h='package require tcltest\nset s $S; set c $C; set d $D; set w 0\n'
        if i%3==0:return h+t%1%('-setup {'+R.choice(DYN)+'} ',b)
        if i%3==1:return h+t%1%('',R.choice(DYN))+t%2%('',b)
        return h+t%1%('',b)
    if i%2:return 'proc p {s c d} {\nset w 0\n'+b+'\n}\np $S $C $D\n'
    return 'set s $S; set c $C; set d $D; set w 0\n'+b+'\n'
P=[prog(i) for i in range(N)]
D='/tmp/r/wdyn';os.makedirs(D,exist_ok=True)
def one(i):
    t=P[i];src='set S [lindex $argv 0]; set C [lindex $argv 1]; set D [lindex $argv 2]\n'+('set argv {}\n' if os.environ.get('TST') else '')+t;f=f'{D}/{os.getpid()}.{i}.tcl';open(f,'w').write(src);bad=0;other=0
    for c in '01':
        for d in '01':
            r=subprocess.run(['tclsh'+V,f,'set x 1',c,d],capture_output=True,text=True,timeout=20)
            if os.environ.get('TST') and '==== t' in r.stdout:r.returncode=1;r.stderr=r.stdout
            if r.returncode:
                if re.search(r'can\'t read "x": no such variable\n.*(?:while executing|"puts \$x")',r.stderr,re.S):bad+=1
                else:other=r.stderr.split('\n')[0]
    w=[]
    for b in B:
        r=subprocess.run(['/home/user/bin/tcl-'+b,'diag','--enable','W210','--dialect','tcl'+V,f],capture_output=True,text=True,timeout=60);assert 'diagnostics=' in r.stderr,r.stderr[:200]
        w.append(bool(re.search(r"W210 +Variable 'x'",r.stdout)))
    os.unlink(f);return i,bad,other,w
c=collections.Counter();ex=collections.defaultdict(list)
with ThreadPoolExecutor(int(os.environ.get('J','3'))) as e:
    for i,bad,other,(n,o) in e.map(one,range(N)):
        if other:c['other error']+=1;ex['other error'].append((i,other));continue
        k='always' if bad==4 else 'some' if bad else 'false';c[k,'new' if n else '-','old' if o else '-']+=1
        if n!=o:ex[f'{k} '+('NEW' if n else 'LOST')].append(i)
print(V,N,B,'(kind, new warns, old warns)',dict(c))
print('always fails, LOST',len(ex['always LOST']),'NEW',len(ex['always NEW']),'| fails for some c, d, LOST',len(ex['some LOST']),'NEW',len(ex['some NEW']),'| false NEW',len(ex['false NEW']),'false GONE',len(ex['false LOST']))
for k in('always LOST','false NEW','some LOST'):
    for i in sorted(ex[k],key=lambda i:len(P[i]))[:int(os.environ.get('SHOW','3'))]:print('##',k,i);print(P[i])
if ex['other error']:print(collections.Counter(x for _,x in ex['other error']).most_common(4))
