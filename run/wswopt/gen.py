"""Random programs for `tcl opt`: a variable is set before, and read, written or unset inside switch (every form) or a body built by list.
SEED=1 N=300 J=2 python3 gen.py 8.6 NEW BASE...     prints programs whose output under tclsh changes ("WORSE NEW" must be 0)
ODD=1 makes only switches with an option in a variable. KEEP=dir keeps the programs. A changed error text alone is counted as "text". Values of $argv 0: 0, 1, abc, -glob, --, -exact (an option in the value moves the words of switch)."""
import os,sys,random,subprocess,tempfile,collections
from concurrent.futures import ThreadPoolExecutor
V,*B=sys.argv[1:];E=os.environ.get;R=random.Random(int(E('SEED','1')));N=int(E('N','300'));J=int(E('J','2'));BIN=E('BIN','/home/user/bin');D=E('KEEP') or tempfile.mkdtemp(prefix='wswopt');os.makedirs(D,exist_ok=True)
old=V in('8.4','8.5')
PRE='''proc sg {n v} {uplevel 1 [list set $n $v]}
proc un {n} {upvar 1 $n v; unset v}
proc rd {n} {upvar 1 $n v; return $v}
proc id {x} {return $x}
namespace eval nn {proc un {n} {uplevel 1 [list unset $n]}; proc add {n} {upvar 1 $n v; append v !}}
'''
v=lambda:R.choice('nmk')
c=lambda:R.choice(['$c','$c','$c','$g','$c$g','[id $c]','abc','1','0'])
def act():
    a=v();return R.choice([f'unset {a}']*4+[f'puts [set {a}]',f'puts ${a}',f'puts ${a}',f'incr {a}',f'append {a} x',f'lappend {a} y',f'set {a} 7',f'set {a} $c',f'un {a}',f'nn::un {a}',f'nn::add {a}',f'sg {a} 3',f'puts [rd {a}]',f'puts [info exists {a}]',f'puts "v ${a}"',f'set {a} [string length ${a}]',f'unset -nocomplain {a}',f'error ${a}',f'puts [expr {{${a} eq "41"}}]','',f'global {a}'])
def lst():
    a=v();return R.choice([f'[list unset {a}]']*4+[f'[list incr {a}]',f'[list append {a} x]',f'[list set {a} $c]',f'[list set {a}]',f'[list puts ${a}]',f'[list sg {a} $c]',f'[list un {a}]',f'[list nn::un {a}]',f'[list nn::add {a}]',f'[list eval [list unset {a}]]',f'[list catch [list unset {a}]]',f'[list lappend {a} $c]',f'[list puts [info exists {a}]]',f'[list unset -nocomplain {a}]',f'[list if $c [list unset {a}]]',f'[list uplevel 0 [list unset {a}]]',f'[list error ${a}]','[list id $c]',f'[list eval {{puts ${a}}}]'])
SV=lambda:R.choice(['$s1','$s2','$s3'])
def body(d=1):
    q=R.random()
    if q<.42:return '{'+'; '.join(filter(None,(act() for _ in range(R.randint(1,2)))))+'}'
    if q<.72:return lst()
    if q<.86:return SV()
    if d>2:return '{}'
    return '{\n%s\n}'%st(d+1)
def lb():return lst() if R.random()<.8 else SV()
PT=lambda:R.choice(['0','1','abc','a*','{a b}','$g','$c','5','{}','*','[id 1]'])
def sw(d):
    n=R.randint(1,3);p=[PT() for _ in range(n)];df=R.random()<.6
    o=R.choice(['','','','-- ','-exact ','-exact -- ','-glob ','-glob -- ','-regexp -- ' if not any('*' in x for x in p) else '-glob -- ']);w=c();f=R.random();lit=[x if x[0] not in '$[' else 'abc' for x in p]
    prs=lambda q,b:' '.join(f'{x} {"-" if i<n-1 and R.random()<.2 else b()}' for i,x in enumerate(q))+(' default '+b() if df else '')
    brace=lambda:'{\n%s\n}'%prs(lit,lambda:'{'+'; '.join(filter(None,(act() for _ in range(R.randint(1,2)))))+'}')
    if f<.25:return f'switch {o}{w} {brace()}'
    if f<.5:
        if n==1 and not df:df=True
        return f'switch {o}{w} {prs(p,lambda:body(d+1))}'
    if f<.8:
        l='[list %s]'%prs(p,lambda:R.choice(['{%s}'%act(),lst(),SV()]));return R.choice([f'switch {o}{w} {l}',f'switch {o}{w} {l}',f'set l {l}\nswitch {o}{w} $l',f'switch {o}{w} [concat {l}]'])
    if f<.87:return f'set l {brace()}\nswitch {o}{w} $l'
    if f<.94:return f'eval [list switch {o}{w} {brace()}]'
    if f<.97:return f'switch {R.choice(["$c","$c $g","$c --"])} {w} {prs(p,lambda:body(d+1))}'
    return f'set cmd switch\n$cmd {o}{w} {brace()}'
def co(d):
    b=lb;return R.choice([lambda:f'if {{$g eq "abc"}} {b()}',lambda:f'if {{$c eq "1"}} {b()} else {b()}',lambda:f'if {{$c ne "0"}} {{set w 2}} else {b()}',lambda:f'set q 0\nwhile {{[incr q]<2}} {b()}',lambda:f'for {{set q 0}} {{$q<1}} {{incr q}} {b()}',lambda:f'for {b()} {{0}} {{}} {{}}',lambda:f'foreach q {{1}} {b()}',lambda:f'foreach q [list $c $g] {b()}',lambda:f'foreach q {{}} {b()}',lambda:f'catch {b()}',lambda:f'if {{[catch {b()} r]}} {{puts bad}} else {{puts "r $r"}}',lambda:f'eval {b()}',lambda:f'uplevel 0 {b()}',lambda:f'time {b()}',lambda:f'time {b()} 2',lambda:f'namespace eval :: {b()}',lambda:f'eval {b()} {{}}',lambda:f'set s {b()}\neval $s',lambda:f'set s {b()}\ncatch $s',lambda:f'proc h{R.randint(0,9)} {{}} {{return 1}}\neval {b()}']+([] if old else [lambda:f'dict for {{i j}} {{1 2}} {b()}',lambda:f'dict for {{i j}} [list 1 $c 2 $g] {b()}',lambda:f'set dd {{n 4}}\ndict with dd {b()}',lambda:f'puts [lmap q {{1}} {b()}]',lambda:f'lmap q $g {b()}',lambda:f'try {b()}',lambda:f'try {b()} finally {{puts f}}',lambda:f'try {b()} on error {{}} {{puts e}}',lambda:f'try {{error x}} on error {{}} {b()}',lambda:f'try {{set w 1}} finally {b()}',lambda:f'try {b()} on ok {{}} {b()}',lambda:f'puts [dict map {{i j}} {{1 2}} {b()}]']))()
def st(d=0):
    x=sw(d) if R.random()<.55 else co(d)
    q=R.random()
    if '\n' in x and x.startswith('proc'):return x
    if q<.3:return 'catch {%s}'%x
    if q<.36:return 'if {[catch {%s} r]} {puts bad}'%x
    if q<.42 and not old:return 'try {%s} on error {} {puts err}'%x
    if q<.47 and d<2:return 'foreach t {1 2} {\n%s\n}'%x
    if q<.52 and d<2:return 'if {$g eq "abc"} {\n%s\n}'%x
    return x
def setv(a):return R.choice([f'set {a} 41']*4+[f'set {a} $c',f'set {a} [id 5]',f'append {a} 41',f'set {a} [list 1 2]',f'set {a} [expr {{40 + 1}}]',f'lappend {a} 41'])
def prog():
    o=[f'set s1 {{unset {v()}}}',f'set s2 [list incr {v()}]','set s3 {%s}'%act(),'set w 0']
    for _ in range(R.randint(1,3)):
        for a in R.sample('nmk',R.randint(1,3)):o.append(setv(a))
        o.append(st())
        if R.random()<.6:o.append(R.choice(['foreach z {n m k} {puts "$z [info exists $z]"}','if {[info exists n]} {puts $n}','if {[info exists m]} {puts "m $m"}','puts [catch {set k} e]','puts $n','puts "k $k"','catch {puts $m}','puts [info exists n][info exists m][info exists k]']))
    b='\n'.join(o);q=R.random()
    pre=PRE
    if q<.4:t='set c [lindex $argv 0]\nset g abc\n'+b
    elif q<.9:t='proc go {c g} {\n%s\n}\nputs [catch {go [lindex $argv 0] abc} e]\nputs $e'%b
    else:t='namespace eval app {\nvariable c [lindex $argv 0]\nvariable g abc\n%s\n}'%b
    return pre+t+'\nputs end\n'
def plain():
    a=v();w=R.choice(['$c','$c','$g']);b=lambda:R.choice(['{%s}'%act()]*3+[lst(),SV()]);p=' '.join(f'{x} {b()}' for x in R.sample(['0','1','abc','a*','b','$g'],R.randint(1,2)));x='switch %s%s %s%s'%(R.choice(['','','-- ','-glob -- ']),w,p,R.choice([' default {}',' default '+b(),'']))
    if R.random()<.45: # an odd number of words: valid only if the value is an option
        x=x.replace(w,w+' '+R.choice(['abc','abc','0','$g','b']),1)
    if not 'default' in x and p.count(' ')<3 and p.count('{')<2 and R.random()<.8:x+=' default {}'
    return x if R.random()<.7 else 'catch {%s}'%x
def odd():
    """ODD=1: switch whose option comes from a variable, so that patterns and bodies move by one word"""
    a=v();b=lambda:R.choice(['{%s}'%act()]*2+[f'{{unset {a}}}',f'{{puts ${a}}}',f'{{incr {a}}}',f'{{append {a} x; puts ${a}}}',f'[list unset {a}]',f'[list puts ${a}]',lst(),SV()])
    h=R.choice(['$c abc','$c abc','$c $g','$c "abc"','$c [id abc]','$c -- abc','$c $c abc','-nocase $c abc','[id $c] abc','"$c" abc','{*}[list $c abc]','{*}$c abc','$c a$c']);n=R.randint(0,2)
    q=R.choice(['a*','a*','abc','$g','b','default','a']);p=' '.join([f'{q} {b()}']+[f'{x} {b()}' for x in R.sample(['0','abc','a*','b'],n)])+R.choice(['',' default {}',' default '+b()])
    if R.random()<.2:p='[list %s]'%p
    x=f'switch {h} {p}';return R.choice(['%s','%s','%s','catch {%s}','if {[catch {%s} r]} {puts bad}','if {$g eq "abc"} {%s}','eval {%s}'])%x
def small():
    """one construct after a set, few unknown commands, so that the optimiser is sure enough to act"""
    while 1:
        x=odd() if E('ODD') else st(1) if R.random()<.6 else plain()
        if len(x)<160 and not any(w in x for w in('nn::','sg ','proc h','global')) :break
    a=[setv(z) for z in 'nmk' if z in x or R.random()<.2];b=[f'set {q} '+R.choice(['{unset %s}','{puts $%s}','{incr %s}','[list unset %s]','{set %s 3}'])%v() for q in('s1','s2','s3') if '$'+q in x]
    o=a+b+(['set w 0'] if '$w' in x else []);R.shuffle(o);t=R.random()
    o+=[x]+([] if t<.45 else ['puts $n' if t<.6 else 'puts [info exists n]' if t<.7 else 'catch {puts $k}' if t<.8 else f'set {v()} 9'])
    b='\n'.join(o);pre=''.join(l+'\n' for l in PRE.split('\n') if l.startswith('proc ') and l.split()[1]+' ' in b)
    if R.random()<.7:return pre+'proc go {c g} {\n%s\n}\nputs [catch {go [lindex $argv 0] abc} e]\nputs $e\n'%b
    return pre+'set c [lindex $argv 0]\nset g abc\n'+b+'\nputs end\n'
P={f'p.{i:04}':(small() if E('ODD') or R.random()<.75 else prog()) for i in range(N)}
P['known']='proc go {g} {\nset n 41\nswitch $g abc a* {unset n} default {}\n}\nputs [catch {go [lindex $argv 0]} e]\nputs $e\n' # 0b08274bca breaks it: must show as worse there
for k,t in P.items():open(f'{D}/{k}.tcl','w').write(f'#@@ {k}\n{t}')
K=sorted(P)
def run(t):
    o=[]
    for a in('0','1','abc','-glob','--'):
        try:p=subprocess.run(['prlimit','--cpu=5','tclsh'+V,'/dev/stdin',a],input=t,capture_output=True,text=True,errors='replace',timeout=60);o.append((p.returncode,p.stdout,(p.stderr.split('\n') or [''])[0]))
        except subprocess.TimeoutExpired:o.append('time')
    return o
MK='#@@ '
def opt(b):
    """many files in one call; each program starts with its marker line"""
    r={}
    def g(i):
        X=K[i::J*4]
        if not X:return
        p=subprocess.run([f'{BIN}/tcl-{b}','opt','--dialect','tcl'+V]+(['--profile',E('PROFILE')] if E('PROFILE') else [])+[f'{D}/{k}.tcl' for k in X],capture_output=True,text=True,errors='replace')
        o=p.stdout.split('\n\n# -------------\n# optimised:')[0].split(MK)[1:]
        for q in o:k,t=q.split('\n',1);r[k]=t.rstrip('\n')+'\n'
        for k in X:r.setdefault(k,None)
    with ThreadPoolExecutor(J) as e:list(e.map(g,range(J*4)))
    return r
strip=lambda s:[x if isinstance(x,str) else (x[0],x[1]) for x in s]
if __name__=='__main__':
    with ThreadPoolExecutor(J) as e:
        T=dict(zip(K,e.map(lambda k:run(P[k]),K)));bad={}
        print(V,D,N,'programs; end normally for some value',sum(any(x[0]==0 for x in T[k] if x!='time') for k in K),flush=True)
        for b in B:
            O=opt(b);cache={};U=[k for k in K if O[k] is not None and O[k].rstrip()!=P[k].rstrip()]
            Q=dict(zip(U,e.map(lambda k:run(O[k]),U)));bad[b]={k for k in U if strip(Q[k])!=strip(T[k])};tx={k for k in U if k not in bad[b] and Q[k]!=T[k]}
            print(b,'changed text of',len(U),'failed',sum(O[k] is None for k in K),'other output',len(bad[b]),'error text only',len(tx),*sorted(bad[b])[:12],flush=True)
        for b in B[1:]:print('WORSE',B[0],'than',b,len(bad[B[0]]-bad[b]),*sorted(bad[B[0]]-bad[b]),'| better',len(bad[b]-bad[B[0]]))
