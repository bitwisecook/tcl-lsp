"""wbrk: two or three commands in one bracket, or brackets and reads in the words of one command, and W210 against tclsh.
N=3000 SEED=1 python3 gen.py 8.6 NEW [OLD...]   TWO=0.8: mostly the command and the bracket that reads in two statements.   builds are /home/user/bin/tcl-TAG (BIN=folder)
Truth: every program runs p with several inputs. never = no run says `"r": no such variable`; true = every run does; some = others."""
import os,random,re,subprocess,sys,collections
from concurrent.futures import ThreadPoolExecutor
V,*B=sys.argv[1:];N=int(os.environ.get('N',3000));SEED=int(os.environ.get('SEED',1));BIN=os.environ.get('BIN','/home/user/bin')
TWO=float(os.environ.get('TWO',0));R=random.Random(SEED);D=f'w{V}-{SEED}-{TWO}';os.makedirs(D,exist_ok=True)
W={'scan':'scan $c %c r','scand':'scan $c %d r','scan2':'scan $c %c%c q r','bin':'binary scan $c a r','binI':'binary scan $c I r','re':'regexp {b(.)} $c r','rem':'regexp {(b)} $c - r','ren':'regexp -- b $c r','resub':'regsub b $c x r'}
S={'set':'set r $c','setc':'set r [string length $c]','lap':'lappend r 1','inc':'incr n; set r 2','cat':'catch {error x} r','catv':'catch {set r 1}','ifs':'if {$c eq {b}} {scan $c %c r}','if2':'if {$c eq {b}} {set r 1}','fe':'foreach r $c {}','fe0':'foreach r {} {}','gets':'string length $c','oth':'scan $c %c q','un':'unset -nocomplain r','un1':'catch {unset r}','help':'fill r','helpc':'maybe $c r','wh':'while {$n < 1} {incr n; set r 1}','sw':'switch -- $c b {set r 1} default {}','ev':'eval {set r 1}','evs':'eval {scan $c %c r}','ass':'lassign {1 2} q r' if V!='8.4' else 'set r 3','no':'set q 1','arr':'array set r2 {a 1}'}
X={'set':'set r','ex':'expr {$r + 1}','exe':'expr {$r eq {x}}','fmt':'format %s $r','ret':'string length $r','str':'string cat $r x' if V!='8.4' else 'format %s "$r x"','list':'list $r $c','quot':'set z "<$r>"','inif':'if {$n < 5} {set r}','ifcond':'if {$r eq {1}} {list a} else {list b}','brk':'list [set r]','ie':'if {[info exists r]} {set r}','iec':'info exists r'}
def bracket(r):
    k=r.random();parts=[]
    n=r.choice([1,1,2])
    for _ in range(n):parts.append(r.choice(list(W.values())) if r.random()<.6 else r.choice(list(S.values())))
    if r.random()<.12:parts.insert(r.randrange(len(parts)+1),r.choice(list(X.values())))
    return parts
def prog(r):
    pre=r.choice(['','','','set r 0\n    ','unset -nocomplain r\n    ','scan $c %c r\n    ']) if r.random()<.35 else ''
    k=r.random();b=bracket(r)
    if TWO and r.random()<TWO:
        a=[r.choice(list(W.values())) if r.random()<.7 else r.choice(list(S.values())) for _ in range(r.choice([1,1,2]))]
        x=r.choice(list(X.values()));y=r.choice(['','','set q 1; ','string length $c; '])
        rd=r.choice(['puts [%s]','return [%s]','puts "a[%s]"','set y [%s]','if {[string length [%s]]} {puts x}','if {$c ne {}} {puts [%s]}','foreach i {1 2} {puts [%s]}','puts [list 1 [%s]]','while {$n < 1} {incr n; puts [%s]}'])%(y+x)
        body=a+[rd]
        if r.random()<.15:body=[rd]+a
        if r.random()<.2:body.insert(1,r.choice(['unset r','unset -nocomplain r','set q 2','if {$c eq {b}} {unset -nocomplain r}']))
        if r.random()<.15:body[0]='if {$c ne {b}} {%s}'%body[0]
        return 'proc fill {v} {upvar 1 $v x; set x 1}\nproc maybe {c v} {upvar 1 $v x; if {$c eq {b}} {set x 1}}\nproc p {c} {\n    set n 0\n    set q 0\n    %s%s\n}\n'%(pre,'\n    '.join(body))
    if k<.5:
        s='; '.join(b+[r.choice(list(X.values()))]);t=r.choice(['return [%s]','puts [%s]','set y [%s]\n    puts $y','puts "a[%s]b"','if {[string length [%s]]} {puts x}','puts [list 1 [%s]]','foreach i {1 2} {puts [%s]}','lappend y [%s]','puts [expr {[string length [%s]] + 1}]'])%s
    elif k<.9:
        w=r.choice(list(W.values())) if r.random()<.75 else r.choice(list(S.values()));q='; '.join(b[:-1]+[w]) if r.random()<.3 else w
        t=r.choice(['puts "[%s] $r"','puts [list [%s] $r]','puts [list $r [%s]]','puts "$r [%s]"','puts [set r][%s]','puts [%s][set r]','puts "[%s] [set r]"','list a [%s] b $r','puts [expr {[string length [%s]] + [string length $r]}]','format "%%s%%s" [%s] $r','puts [string length [%s]]$r','set y([%s]) $r','if {[string length [%s]] && $r ne {}} {puts x}','puts [list [%s] [list $c $r]]','return -code ok [%s]$r'])%q
        t=t.replace('%%','%')
    else:
        t='; '.join(b)+'\n    puts [%s]'%'; '.join([r.choice(list(W.values())),r.choice(list(X.values()))])
    return 'proc fill {v} {upvar 1 $v x; set x 1}\nproc maybe {c v} {upvar 1 $v x; if {$c eq {b}} {set x 1}}\nproc p {c} {\n    set n 0\n    set q 0\n    %s%s\n}\n'%(pre,t)
P=[]
seen=set()
while len(P)<N:
    s=prog(R)
    if s not in seen:seen.add(s);P.append(s)
I=['','b','7','abcde','xbcyz1']
drv=open(f'{D}/drv.tcl','w')
drv.write('''foreach f [lsort -dictionary [glob %s/p*.tcl]] {
 set o {}
 foreach c {%s} {
  set i [interp create]
  interp eval $i {rename puts _puts; proc puts args {}}
  set k 0
  if {[catch {interp eval $i [list source $f]; interp eval $i [list p $c]} m]} {set k [expr {[string match {*"r": no such variable*} $m] ? "R" : "E"}]}
  lappend o $k
  interp delete $i
 }
 puts "[file rootname [file tail $f]] $o"
}
'''%(D,' '.join('{%s}'%i for i in I)));drv.close()
for i,s in enumerate(P):open(f'{D}/p{i}.tcl','w').write(s)
o=subprocess.run(['/tmp/steward/bin/tclsh'+V,f'{D}/drv.tcl'],capture_output=True,text=True);assert not o.returncode,o.stderr
T={}
for l in o.stdout.splitlines():
    k,*v=l.split();T[k]='true' if set(v)=={'R'} else 'some' if 'R' in v else 'error' if 'E' in v else 'never'
G={}
for b in B:
    G[b]=set()
    def go(L):
        r=subprocess.run([f'{BIN}/tcl-{b}','diag','--dialect','tcl'+V]+[f'{D}/{k}.tcl' for k in L],capture_output=True,text=True);assert 'diagnostics=' in r.stderr,r.stderr[:300];return r.stdout
    K=sorted(T)
    with ThreadPoolExecutor(3) as e:
        for x in e.map(go,[K[i:i+150] for i in range(0,len(K),150)]):G[b]|=set(re.findall(r"/(p\d+)\.tcl:\d+:\d+: \w+ +W210 +Variable 'r'",x))
print(V,'seed',SEED,len(T),dict(collections.Counter(T.values())))
for b in B:print(f'{b:8}',{t:sum(k in G[b] for k in T if T[k]==t) for t in('never','true','some','error')})
def show(k):return k+': '+' | '.join(x.strip() for x in open(f'{D}/{k}.tcl').read().split('\n')[5:-2])
n=B[0]
for o in B[1:]:
    for t in('never','true','some'):
        l=sorted(k for k in T if T[k]==t and k in G[o]-G[n]);x=sorted(k for k in T if T[k]==t and k in G[n]-G[o])
        print(f'== {n} against {o}, {t}: GONE {len(l)} NEW {len(x)}')
        for k in x[:int(os.environ.get("SHOW",12))]:print('   NEW ',show(k))
        if t!='never':
            for k in l[:int(os.environ.get("SHOW",12))]:print('   GONE',show(k))
