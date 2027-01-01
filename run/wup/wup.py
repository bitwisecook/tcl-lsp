"""wup: W210 after a script that `uplevel` runs in the global frame (or another), built by list, concat, quotes: at the top level, in procedures, namespaces and tcltest bodies.
SEED=1 N=4000 python3 wup.py 8.6 NEW OLD...   TABLE=1: every form once.  Truth: tclsh. never = program reads b without error; true = `can't read "b"`."""
import os,random,re,subprocess,sys,collections,itertools
from concurrent.futures import ThreadPoolExecutor
V,*B=sys.argv[1:];N=int(os.environ.get('N',4000));SEED=int(os.environ.get('SEED',1));TABLE=os.environ.get('TABLE');R=random.Random(SEED)
HERE=f'/tmp/r/wup/{V}-{SEED}-{"t" if TABLE else N}';os.makedirs(HERE,exist_ok=True)
C={'set':'set b 1','setz':'set z 1','rd':'set b','app':'append b x','lap':'lappend b x','inc':'incr b' if V!='8.4' else 'append b 1','un':'unset b','unz':'unset z','arr':'array set b {x 1}','fe':'foreach b {1 2} {}','fee':'foreach b {} {}','fez':'foreach z {1 2} {}','ev':'eval {set b 1}','evz':'eval {set z 1}','h':'sb','hz':'sz','hn':'setn b','hnz':'setn z','hu':'ub','if':'if 1 {set b 1}','if0':'if {$c} {set b 1}','puts':'puts x','glob':'global b','scan':'scan 5 %d b','scanz':'scan 5 %d z','re':'regexp a a b','gl':'set ::b 1','upv':'upvar #0 z b','cat':'catch {error x} b','catz':'catch {set b 1}','pset':'puts [set b 1]','psetz':'puts [set z 1]','proc':'proc b {} {}','err':'error x','seterr':'if 1 {set b 1; error x}','errset':'if 1 {error x; set b 1}','info':'info exists b','lset':'sete b','nse':'namespace eval :: {set b 1}','nsq':'namespace eval q {set b 1}','up':'uplevel #0 {set b 1}','var':'variable b 1','wh':'while 1 {set b 1; break}','try':'try {set b 1} finally {}' if V>='8.6' else 'set b 1','sw':'switch x x {set b 1}'}
L=['#0']*5+['0','1']
def script(c,r):
    """how the command is handed over"""
    f=r.choice(['list']*6+['brace','quote','conc','args','lvar','evl','cmdvar','word1','word2','lst2','fmt','join'])
    if f=='list':return f'[list {c}]'
    if f=='brace':return '{%s}'%c
    if f=='quote':return '"%s"'%c if '"' not in c else '{%s}'%c
    if f=='conc':return f'[concat {c}]'
    if f=='args':return c if not c.startswith('[') else '{%s}'%c
    if f=='lvar':return '$scr','set scr [list %s]'%c
    if f=='evl':return '[list eval [list %s]]'%c
    if f=='cmdvar':w=c.split(' ',1);return f'[list $cmd {w[1]}]' if len(w)>1 else f'[list $cmd]',f'set cmd {w[0]}'
    if f=='word1':w=c.split(' ',1);return f'[list {w[0]}] {w[1]}' if len(w)>1 else f'[list {c}]'
    if f=='word2':w=c.split(' ');return f'[list {w[0]} {w[1]}] {" ".join(w[2:])}' if len(w)>2 and w[1][0] not in '{[' else f'[list {c}]'
    if f=='lst2':return f'"[list {c}]; set z 3"'
    if f=='fmt':return '[format {%s} 1]'%c.replace('%','%%')
    return f'[join [list {c}]]' if '{' not in c else f'[list {c}]'
W=['catch {%s}']*6+['catch {%s} m','set rc [catch {%s}]','if {[catch {%s} m]} {puts $m}','if {[catch {%s}]} {puts x} else {puts y}','foreach i {1 2} {catch {%s}}','catch {foreach i {1 2} {%s}}','catch {puts x; %s}','catch {%s; puts x}','catch {if 1 {%s}}','catch {catch {%s}}','catch {set z [%s]}','catch {eval {%s}}','if 1 {catch {%s}}','if {$c} {catch {%s}}','eval {catch {%s}}','if {![catch {%s}]} {puts $b}','catch {uplevel #0 {%s}}','while {[incr k] < 2} {catch {%s}}','catch {if {$c} {%s}}','catch {puts [%s]}','if {[catch {%s}]} {return -code ok}' ]+(['try {%s} on error m {}','catch {try {%s} finally {puts f}}'] if V>='8.6' else [])
up=lambda a,l:f'{R.choice(["uplevel"]*9+["::uplevel"])} {l} {a}'
RD=['puts $b']*6+['puts [set b]','set y "<$b>"','if {$b eq 1} {puts x}' if V!='8.4' else 'if {$b == 1} {puts x}','puts [list $b $z]','foreach q $b {puts $q}','if {[info exists b]} {puts $b}','puts [string length $b]','append b x; puts $b','puts $b(x)','set b 2; puts $b','proc rr {} {global b; puts $b}; rr','for {set i 0} {$i < 2} {incr i} {puts $b}','lappend o $b','return $b']
def one(r,w=None,c=None,place=None):
    pre=[];c=c or r.choice(list(C));a=script(C[c],r) if not TABLE else f'[list {C[c]}]'
    if isinstance(a,tuple):pre.append(a[1]);a=a[0]
    l=r.choice(L) if not TABLE else '#0'
    st=(w or r.choice(W))%up(a,l)
    return pre,st,c
def prog(r,w=None,c=None,place=None):
    S=[]
    if not TABLE:
        for _ in range(r.choice([0,0,0,1])):
            S.append(r.choice(['set b 0','unset -nocomplain b' if V!='8.4' else 'catch {unset b}','catch {unset b}','if {$c} {set b 1}','sb','set ::b 3','catch {uplevel #0 [list set z 1]}','puts hi','variable b','global b','upvar #0 z b']))
    for _ in range(1 if TABLE else r.choice([1,1,1,2])):
        p,s,c=one(r,w,c if TABLE else None);S+=p+[s]
    S.append('puts $b' if TABLE else r.choice(RD));p=place or r.choice(['top']*5+['proc','proc','gproc','tst','tstg','ns','evt','nsproc','tstproc'])
    b='\n'.join(S);H='set c 0\nset k 0\nproc sb {} {set ::b 1}\nproc sz {} {set ::z 1}\nproc ub {} {unset ::b}\nproc setn {n} {upvar 1 $n q; set q 1}\nproc sete {n} {global $n; set $n 1}\n'
    if p=='top':t=H+'set z 0\n'+b
    elif p in('proc','gproc','nsproc'):
        n={'nsproc':'::nn::p'}.get(p,'p');t=H+('namespace eval nn {}\n' if p=='nsproc' else '')+'set ::z 0\nproc %s {} {\n  set c 0; set k 0; set z 0\n%s%s\n}\n%s'%(n,'  global b\n' if p=='gproc' else '',b,n)
    elif p=='ns':t=H+'set z 0\nnamespace eval nn {\n  variable c 0; variable k 0; variable z 0\n%s\n}'%b
    elif p=='evt':t=H+'set z 0\neval {\n%s\n}'%b
    elif p=='tstproc':t=H+'set z 0\npackage require tcltest\nproc p {} {\n  set c 0; set k 0; set z 0\n%s\n}\ntcltest::test a-1 x {\n  p\n} {}'%b
    else:t=H+'set z 0\npackage require tcltest\n%s'%('tcltest::test a-1 x {\n%s\n} {}'%b if p=='tst' else 'namespace import tcltest::*\ntest a-1 x -body {\n%s\n} -result {}'%b)
    return t+'\n',(p,c)
P={};K2={}
if TABLE:
    for w,c,p in itertools.product(dict.fromkeys(W),C,['top','proc','gproc','tst']):t,k=prog(R,w,c,p);K2[len(P)]=(p,c,w);P[len(P)]=t
else:
    while len(P)<N:t,k=prog(R);K2[len(P)]=k;P[len(P)]=t
for i,t in P.items():open(f'{HERE}/p{i}.tcl','w').write(t)
TC=f'{HERE}/drv.tcl'
open(TC,'w').write('''package require tcltest
set dir [lindex $argv 0]
foreach f [lrange $argv 1 end] {
 set i [interp create]
 interp eval $i {package require tcltest; set ::tcltest::testConstraints(x) 1; proc ::_o args {append ::out [join $args]\\n}; rename ::puts ::_puts; proc ::puts args {append ::out [lindex $args end]\\n}; namespace eval ::tcltest {proc puts args {append ::out [lindex $args end]\\n}; proc PrintError {m} {append ::out $m}}; rename exit {}; proc exit args {}}
 set e [catch {interp eval $i [list source $dir/p$f.tcl]} m]
 set out {}; catch {set out [interp eval $i {set ::out}]}
 set miss [string match {*can't read "b"*} "[expr {$e==1?$m:{}}]$out"]
 _x $f [expr {$miss ? "true" : $e == 1 ? "error" : "never"}]
 interp delete $i
}
'''.replace('_x $f','puts "$f '[:-4]+' $f').replace('puts "$f $f','puts -nonewline "$f "; puts') if False else '''package require tcltest
set dir [lindex $argv 0]
foreach f [lrange $argv 1 end] {
 set i [interp create]
 interp eval $i {package require tcltest; set ::out {}; rename ::puts ::_puts; proc ::puts args {append ::out [lindex $args end] \\n}; namespace eval ::tcltest {proc puts args {append ::out [lindex $args end] \\n}}}
 set e [catch {interp eval $i [list source $dir/p$f.tcl]} m]
 set out [interp eval $i {set ::out}]
 if {$e != 1} {set m {}}
 set miss [string match {*can't read "b*: no such variable*} $m$out]
 puts "$f [expr {$miss ? "true" : $e == 1 ? "error" : "never"}]"
 interp delete $i
}
''')
def truth(L):
    r=subprocess.run(['/tmp/steward/bin/tclsh'+V,TC,HERE]+[str(i) for i in L],capture_output=True,text=True,timeout=280)
    if r.returncode or len(r.stdout.split('\n'))-1<len(L):
        if len(L)==1:return [(L[0],'crash')]
        return sum((truth(L[i::2]) for i in(0,1)),[])
    return [(int(a),b) for a,b in(x.split() for x in r.stdout.splitlines())]
I=sorted(P)
with ThreadPoolExecutor(3) as e:T=dict(sum(e.map(truth,[I[i:i+100] for i in range(0,len(I),100)]),[]))
G={}
def diag(b,L):
    r=subprocess.run([f'/home/user/bin/tcl-{b}','diag','--enable','W210','--dialect','tcl'+V]+[f'{HERE}/p{i}.tcl' for i in L],capture_output=True,text=True);assert 'diagnostics=' in r.stderr,r.stderr[:300]
    return [int(x) for x in re.findall(r"/p(\d+)\.tcl:\d+:\d+: \w+ +W210 +Variable 'b",r.stdout)]
for b in B:
    with ThreadPoolExecutor(3) as e:G[b]=set(sum(e.map(lambda s:diag(b,I[s:s+200]),range(0,len(I),200)),[]))
print(V,'seed',SEED,len(I),dict(collections.Counter(T.values())))
for b in B:print(f'{b:8}',{t:sum(T[i]==t and i in G[b] for i in I) for t in('true','never','error')})
S=int(os.environ.get('SHOW',10));n=B[0]
def body(i):
    t=P[i].split('proc sete')[1].split('\n',1)[1]
    return ' | '.join(x.strip() for x in t.split('\n') if x.strip())[:260]
for o in B[1:]:
    for t,bad in(('true','GONE'),('never','NEW')):
        g=sorted(i for i in I if T[i]==t and i in G[o]-G[n]);x=sorted(i for i in I if T[i]==t and i in G[n]-G[o])
        print(f'== {n} against {o}, {t}: GONE {len(g)} NEW {len(x)}')
        l=g if bad=='GONE' else x
        print('   by place',dict(collections.Counter(K2[i][0] for i in l)),'by command',dict(collections.Counter(K2[i][1] for i in l).most_common(12)))
        for i in sorted(l,key=lambda i:len(P[i]))[:S]:print(f'   {bad} p{i}:',body(i))
