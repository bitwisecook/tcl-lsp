"""Random taint programs with the truth from tclsh: python3 gen.py 8.6 NEW [OLD...]   (SEED, N, BIN, J)
Each sink `eval $x` or `expr $x` is replaced by a check that tells whether the value holds text read from input.
true = input reaches the sink in tclsh. For NEW against each OLD: "true LOST" and "false NEW" must be 0."""
import sys,os,re,random,subprocess,collections,tempfile
from concurrent.futures import ThreadPoolExecutor
V,*B=sys.argv[1:];N=int(os.environ.get('N','400'));R=random.Random(int(os.environ.get('SEED','1')));BIN=os.environ.get('BIN','/home/user/bin')
HELP='''proc mf {text name} {set f 1; return $name}
proc first {a b} {return $a}
proc run {s} {uplevel 1 $s}
proc runl {s n} {eval $s}
proc noop {args} {return 0}
proc setg {} {global x; set x [gets stdin]; return 0}
proc clrg {} {global x; set x 1; return 0}
proc copyg {} {global x y; set y $x; return 0}
proc rd {} {return [gets stdin]}
proc setu {n} {upvar 1 $n v; set v [gets stdin]; return 0}
proc clru {n} {upvar 1 $n v; set v 2; return 0}
'''
c=[0]
def v():return R.choice('xxy')
def sink(q='$'):
    c[0]+=1;return R.choice(['@%d@eval@ %s%s','@%d@eval@ %s%s','@%d@expr@ %s%s + 1'])%(c[0],q,v())
def word():return R.choice(['{gets stdin}','{puts [gets stdin]}','{set y [gets stdin]}','{set x [gets stdin]}','{set y 3}','{list $x}','$x','$y','"a $x"','{a $y}','[gets stdin]','[list set y $x]','abc'])
def val():return R.choice(['1','1','[gets stdin]','[gets stdin]','$x','$y','[rd]','[string length $x]','[string trim $x]','"p$y"',f'[mf {word()} cat]',f'[mf {word()} cat]',f'[first {word()} cat]',f'[run {word()}]',f'[runl {word()} n]',f'[list {word()}]',f'[string length {word()}]','[lindex [list $x $y] 1]'])
def st(d=0):
    k=R.random()
    if k<.3:return f'set {v()} {val()}'
    if k<.5:return R.choice(['noop','noop $x','noop {set x [gets stdin]}','setg','clrg','copyg',f'setu {v()}',f'clru {v()}',f'run {word()}',f'mf {word()} n','catch setg','eval noop',f'after 1 {{set z {v()}}}'])
    if k<.72:return 'catch {%s}'%sink()
    if k<.86 or d>1:
        i=R.choice(['interp eval $i {%s}','interp eval $i {%s}','$i eval {%s}','interp eval {} {%s}']);b=R.choice(['set x 1; catch {%s}'%sink(),'catch {%s}'%sink(),'set x [gets stdin]; catch {%s}'%sink(),'set %s 1'%v(),'set %s [gets stdin]'%v()])
        return R.choice([f'set {v()} [%s]'%(i%b),i%b,i%b,'interp eval $i [list set %s $%s]'%(v(),v()),'interp eval $i "set %s $%s"'%(v(),v())])
    b='\n'.join(st(d+1) for _ in range(R.randint(1,3)))
    return R.choice(['if {$k} {\n%s\n}','if {!$k} {\n%s\n}','foreach m {1 2} {\n%s\n}','catch {\n%s\n}','eval {\n%s\n}','if {$k} {\n%s\n} else {set x 1}'])%b
def prog():
    c[0]=0;w=R.choice(['top','top','proc','test','test'])
    if w=='test':
        b='';imp=R.choice([1,1,0]);t='test' if imp else 'tcltest::test'
        for i in range(R.randint(2,3)):b+=f'{t} a-{i} d {R.choice(["","-setup {%s} "%st()])}-body {{\n'+'\n'.join(st() for _ in range(R.randint(1,3)))+'\nset z 1\n} -result 1\n'
        for f in('makeFile',):b=b.replace('[mf ',R.choice(['[mf ','[makeFile ' if imp else '[tcltest::makeFile ']))
        return 'package require tcltest\n'+('namespace import ::tcltest::*\n' if imp else '')+HELP+'set i [interp create]; set k 1; set x 1; set y 1\n'+b+'cleanupTests\n'*imp
    b='\n'.join(st() for _ in range(R.randint(3,7)))
    if w=='proc':return HELP+'proc p {k i} {\nset x 1; set y 1\n'+b+'\n}\nset x 1; set y 1\np 1 [interp create]\n'
    return HELP+'set i [interp create]; set k 1; set x 1; set y 1\n'+b+'\n'
D=tempfile.mkdtemp(prefix='wtaint');SK=re.compile(r'@(\d+)@(\w+)@')
P={f'w.{i:04}':prog() for i in range(N)}
CHK='''proc chk {id v} {if {[string match *MARK* $v]} {puts stderr "FLOW $id"} else {puts stderr "CLEAN $id"}; return 1}
rename interp _i
proc interp {a args} {set r [uplevel 1 [list _i $a {*}$args]]; if {$a eq "create"} {_i alias $r chk {} chk; _i share {} stderr $r; catch {_i share {} stdin $r}}; return $r}
'''
def run(k):
    t=P[k];ls=[]
    open(f'{D}/{k}.tcl','w').write(SK.sub(lambda m:m[2],t))
    t2=SK.sub(lambda m:'chk '+m[1],t);t2=re.sub(r'(chk \d+ \$\w) \+ 1',r'\1',t2)
    d=f'{D}/{k}.d';os.mkdir(d);open(f'{D}/{k}.run','w').write(CHK+t2)
    try:e=subprocess.run(['tclsh'+V,f'{D}/{k}.run'],input='set z MARK\n'*60,capture_output=True,text=True,timeout=20,cwd=d).stderr
    except subprocess.TimeoutExpired:e=''
    T={};[T.__setitem__(m[2],T.get(m[2],0) or m[1]=='FLOW') for m in re.finditer(r'(FLOW|CLEAN) (\d+)',e)]
    return k,{i+1:(m[1],T.get(m[1])) for i,l in enumerate(t.split('\n')) for m in SK.finditer(l)}
with ThreadPoolExecutor(int(os.environ.get('J','3'))) as e:
    T=dict(e.map(run,P));K=sorted(P);S={}
    for b in B:
        g=lambda i:subprocess.run([f'{BIN}/tcl-{b}','diag','--dialect','tcl'+V]+[f'{D}/{k}.tcl' for k in K[i::12]],capture_output=True,text=True).stdout
        S[b]={(k,int(l),q) for o in e.map(g,range(12)) for k,l,q in re.findall(r'(?m)^\S*/(w\.\d+)\.tcl:(\d+):\d+: \w+ +(T10\d) ',o) if int(l) in T[k]}
W=lambda s:{(k,l) for k,l,_ in s}
A={(k,l):t for k in K for l,(_,t) in T[k].items()};kind=lambda q:{1:'true',0:'false',None:'not run'}[None if A[q] is None else int(A[q])]
print(V,D,N,'programs, sinks',dict(collections.Counter(map(kind,A))))
for b in B:print(b,'warned',dict(collections.Counter(map(kind,W(S[b])))))
n=W(S[B[0]])
for o in B[1:]:
    w=W(S[o])
    for t,x,q in(('true','LOST',w-n),('true','NEW',n-w),('false','NEW',n-w),('false','GONE',w-n)):
        q=sorted(z for z in q if kind(z)==t);print('vs',o,t,x,len(q),*(f'{k}:{l}' for k,l in q[:12]))
