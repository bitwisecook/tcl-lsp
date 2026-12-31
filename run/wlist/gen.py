"""Random programs that build scripts with list, run them, and read variables; truth from tclsh for both values of $c: python3 gen.py 8.6 NEW OLD...  (SEED, N, BIN, J; FORMS=1: switch, dict for, lmap, try, time)
true = the read always fails. "true LOST" and "false NEW" must be 0, apart from the accepted limits in README.md."""
import os,sys,re,random,subprocess,collections,tempfile
from concurrent.futures import ThreadPoolExecutor
V,*B=sys.argv[1:];R=random.Random(int(os.environ.get('SEED','1')));N=int(os.environ.get('N','300'));BIN=os.environ.get('BIN','/home/user/bin');D=tempfile.mkdtemp(prefix='wlist')
PRE='''proc pq {args} {return $args}
proc pl {n} {set b $n; set a 1; return $b}
proc sg {n} {uplevel 1 [list set $n 1]; return 1}
proc su {n args} {upvar 1 $n v; set v 1}
proc ug {} {global a; set a 1}
proc un {n} {upvar 1 $n v; catch {unset v}; return 1}
namespace eval nn {proc f {args} {return 1}; proc s {n} {upvar 1 $n v; set v 2}}
set c [lindex $argv 0]
'''+('foreach x_ {a b d} {set x$x_ [list set $x_ 5]}\nset h {}\n' if os.environ.get('FORMS') else '')
vv=lambda:R.choice('abd')
def cmd(d=0):
    x=R.random();v=vv();o=vv()
    if x<.34:return R.choice(['list pq $c','list pl $c','list nn::f $c','list ::pq x y','list incr z','list puts -nonewline {}','list expr {1+1}','list string length $c','list lappend z $c','list append w $c','list set w $c','list array set h [list k $c]','list error $c','list return $c'])
    if x<.62:return R.choice([f'list set {v} 1',f'list set {v} $c',f'list sg {v}',f'list su {v} $c',f'list nn::s {v}',f'list incr {v}',f'list lappend {v} $c',f'list append {v} x','list ug',f'list foreach {v} {{1 2}} {{}}',f'list lassign {{1 2}} {v} {o}',f'list catch {{set {v} 1}}',f'list unset -nocomplain {v}',f'list un {v}',f'list global {v}',f'list variable {v} 1',f'list upvar 0 w {v}'])
    if d>1:return 'list pq 1'
    i=cmd(d+1);return R.choice([f'list if 1 [{i}]',f'list if $c [{i}]',f'list eval [{i}]',f'list catch [{i}]',f'list uplevel 0 [{i}]',f'list foreach q {{1 2}} [{i}]',f'list time [{i}]',f'list namespace eval :: [{i}]',f'list apply [list {{}} [{i}]]',f'concat [{i}] ',f'concat [{i}] {{;}} [{cmd(2)}]',f'linsert [{i}] end'])
def run(s):return R.choice(['eval %s','eval %s','catch %s','if 1 %s','if {$c} %s','if {$c} %s else {set w 1}','foreach q {1 2} %s','for {set q 0} {$q<2} {incr q} %s','time %s','uplevel 0 %s','catch {eval %s}','if {[catch %s m]} {set w $m}','namespace eval :: %s','switch $c 0 %s 1 {}','switch $c 0 {set w 1} default %s','{*}%s','set r [eval %s]','set r [catch %s]','try %s finally {}','while {[incr k] < 3} %s','uplevel #0 %s','after 0 %s; update','catch {{*}%s}','if {[llength %s]} {set w 1}','quiet %s','apply [list {} %s]'])%s
SET=lambda:R.choice(['{set %s 1}','{set %s $c}','[list set %s 1]','{incr %s}','$x%s','$x%s','{lappend %s 1}','{eval {set %s 1}}','{su %s}','[list set %s $c]'])%vv()
B_=lambda:SET() if R.random()<.6 else R.choice(['{set w 1}','{list 3}','[list pq $c]','{return -level 0 $c}','{}','{error $c}'])
def forms():
    """FORMS=1: switch with a list of pairs built by list, and dict for, dict map, lmap, try and time with bodies built by list"""
    v=vv();b=lambda:'[%s]'%cmd() if R.random()<.35 else B_()
    q=R.random()
    if q<.18: # scripts as data, no list
        x='$x'+vv();y='$x'+vv();f=R.choice([f'switch $c {x}',f'switch $c 1 {x}',f'switch $c 0 {x} default {y}',f'switch $c default {x}',f'switch -- $c 0 {x} 1 {y}',f'switch -glob -- $c * {x}',f'switch $c {{0 {{eval {x}}} default {{eval {y}}}}}',f'set l "default {{{x}}}"\nswitch $c $l'])
        return R.choice(['catch {%s}','catch {%s}','%s','if {[catch {%s} m]} {set w $m}','try {%s} finally {set w 1}'])%f
    if q<.55:
        p=R.choice(['0 %s 1 %s','0 %s default %s','1 %s default %s','0 - 1 %s','default %s','5 %s 6 %s','0 %s 1 %s default %s','{0} %s default %s','1* %s default %s']);p%=tuple(b() for _ in range(p.count('%s')))
        o=R.choice(['','','-exact ','-- ','-exact -- ','-glob ','-glob -- '])
        f=R.choice(['switch {o}$c [list {p}]','switch {o}$c [list {p}]','switch {o}$c [concat [list {p}]]','set l [list {p}]\nswitch {o}$c $l','switch {o}$c {{*}}[list {p}]','catch [list switch {o}$c [list {p}]]','eval [list switch {o}$c [list {p}]]','catch {{switch {o}$c [list {p}]}}','set r [switch {o}$c [list {p}]]','eval [list switch $c {p}]'])
        return f.replace('{o}',o).replace('{p}',p).replace('{{','{').replace('}}','}') if '{{' in f else f.replace('{o}',o).replace('{p}',p)
    return (lambda f:f%tuple(b() for _ in range(f.count('%s'))))(R.choice(['dict for {i j} {1 2 3 4} %s','dict for {i j} [list 1 $c] %s','dict for {i j} {} %s','dict map {i j} {1 2} %s','lmap i {1 2} %s','lmap i {} %s','set r [lmap i {1 2} %s]','try %s on error {} %s','try {error x} on error {} %s','try {error x} on error {m o} %s finally {set w 1}','try %s finally %s','try {set w 1} on ok {} %s','try {if {$c} {error x}} on error {} %s','try {throw {A B} m} trap {A} {} %s','time %s 2','time %s','time %s 0','foreach i {} %s','while 0 %s','if 0 %s else %s']))
FO=os.environ.get('FORMS')
def st(d=0):
    if FO and R.random()<.6:
        f=forms();return f if R.random()<.8 else 'catch {%s}'%f
    x=R.random();v=vv()
    if x<.55:return run('[%s]'%cmd())
    if x<.62:return f'set s [{cmd()}]\n{run("$s")}'
    if x<.68:return f'set {v} 1' if R.random()<.5 else f'unset -nocomplain {v}'
    if d>1 or x<.78:return 'set w 1'
    b='\n'.join(st(d+1) for _ in range(R.randint(1,2)));return R.choice(['if {$c} {\n%s\n}','foreach j {1 2} {\n%s\n}','catch {\n%s\n}','if {!$c} {\n%s\n} else {set w 2}','eval {\n%s\n}'])%b
P={}
for i in range(N):
    b=[];n=0
    for _ in range(R.randint(2,4)):b+=[st()];n+=1;b+=[f'catch {{puts "R{n} $%s"}} e; #{n}'%vv()] if R.random()<.3 else [f'puts "R{n} [string length $%s]"; #{n}'%vv()]
    b='\n'.join(b);w=R.random()
    P[f'l.{i:04}']=PRE+'proc quiet {args} {}\nset k 0; set z 0; set w 0\n'+(b if w<.5 else 'proc go {c} {\n'+('global xa xb xd\n' if FO else '')+'set k 0; set z 0; set w 0\n%s\n}\ngo $c'%b)+'\n'
RD=re.compile(r'\$([abd])"?\]?"?\}?.*; #(\d+)$')
def one(k):
    t=P[k];open(f'{D}/{k}.tcl','w').write(t);T={};L={}
    # each read on its own: a failing one is reported and the program goes on
    t2=[]
    for i,l in enumerate(t.split('\n'),1):
        m=RD.search(l)
        if m:L[i]=int(m[2]);l=f'if {{[catch {{set {m[1]}}} e_]}} {{puts stderr "BAD {m[2]}"}} else {{puts stderr "OK {m[2]}"}}'
        t2.append(l)
    open(f'{D}/{k}.run','w').write('\n'.join(t2))
    for c in '01':
        try:e=subprocess.run(['tclsh'+V,f'{D}/{k}.run',c],capture_output=True,text=True,timeout=15).stderr
        except subprocess.TimeoutExpired:e=''
        for r,n in re.findall(r'(?m)^(BAD|OK) (\d+)$',e):T.setdefault(int(n),set()).add(r)
    return k,{l:'none' if n not in T else 'true' if T[n]=={'BAD'} else 'some' if 'BAD' in T[n] else 'false' for l,n in L.items()}
K=sorted(P)
with ThreadPoolExecutor(int(os.environ.get('J','2'))) as e:
    T=dict(e.map(one,K));W={}
    for b in B:
        g=lambda i:subprocess.run([f'{BIN}/tcl-{b}','diag','--enable','W210','--dialect','tcl'+V]+[f'{D}/{k}.tcl' for k in K[i::10]],capture_output=True,text=True).stdout
        W[b]={(k,int(l)) for o in e.map(g,range(10)) for k,l in re.findall(r"(?m)^\S*/(l\.\d+)\.tcl:(\d+):\d+: \w+ +W210 ",o) if int(l) in T[k]}
kd=lambda q:T[q[0]][q[1]]
print(V,D,N,'programs, reads',dict(collections.Counter(x for t in T.values() for x in t.values())))
for b in B:print(b,'warned',dict(collections.Counter(map(kd,W[b]))))
n=W[B[0]]
for o in B[1:]:
    for t,x,q in(('true','LOST',W[o]-n),('true','NEW',n-W[o]),('false','NEW',n-W[o]),('false','GONE',W[o]-n)):
        q=sorted(z for z in q if kd(z)==t);print('vs',o,t,x,len(q),*(f'{k}:{l}' for k,l in q[:14]))
