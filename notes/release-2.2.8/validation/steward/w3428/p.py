# packed sets as a result, disabled passes, renamed builtins, moved stores that raise, array set on scalars, array for, try with -
import subprocess,sys,os,itertools
from concurrent.futures import ThreadPoolExecutor
S='/Users/jimd/src/tcl-lsp-steward/bin/tcl-';V=os.environ.get('V','8.6');v=float(V)
P={} # name -> (script, extra options)
def add(k,s,*o): P[k]=(s,list(o))
G={'xyz':['set a x','set b y','set c z'],'num':['set a 0','set b 41','set c 41'],'sp':['set a {p q}','set b {}','set c {r s t}'],'four':['set a 1','set b -2','set c 0x10','set d 010'],'dup':['set a 1','set b 2','set a 3'],'var':['set a 1','set b $n','set c 3'],'arr':['set r(1) x','set b y','set r(2) z'],'big':['set a 9223372036854775807','set b 1','set c incr'],'self':['set a 5','set b $a','set c 7'],'esc':['set a \\x41','set b "q\\tr"','set c {$n}'],'six':['set a 1','set b 2','set c 3','set d 4','set e 5','set f 6'],'cmt':['set a 1 ;# one','set b 2','# mid','set c 3'],'glob':['set ::ga 1','set b 2','set c 3'],'brk':['set a break','set b continue','set c {;}']}
C={'proc':'proc p {n} {%s}\nputs <[p 7]>\n','procnl':'proc p {n} {\n%s\n}\nputs <[p 7]>\n','catch':'proc p {n} {catch {%s} m; return $m}\nputs <[p 7]>\n','if':'proc p {n} {if {$n} {%s}}\nputs <[p 7]>\n','else':'proc p {n} {if {!$n} {return no} else {%s}}\nputs <[p 7]>\n','eval':'proc p {n} {return [eval {%s}]}\nputs <[p 7]>\n','sw':'proc p {n} {switch $n {7 {%s} default {}}}\nputs <[p 7]>\n','top':'set n 7\nset z [eval {%s}]\nputs <$z>\n','topc':'set n 7\ncatch {%s} m\nputs <$m>\n','use':'proc p {n} {%s; return [lsort [info locals]]$b}\nputs <[p 7]>\n','toparg':'set n 7\n%s\nputs [expr {[string length $b] + $argc}]\nputs $b\n','loop':'proc p {n} {foreach i {1 2} {%s; append r $i$b}; return $r}\nputs <[p 7]>\n','trace':'proc t {args} {puts "t $args"}\nproc p {n} {trace variable b w t; %s; return $b}\nputs <[p 7]>\n','inc':'proc p {n} {%s; set k incr; catch {$k a $b} q; return $q}\nputs <[p 7]>\n','ex':'proc p {n} {%s; return [info exists a][info exists b][info exists c]}\nputs <[p 7]>\n','ns':'namespace eval w {variable n 7; %s}\nputs [lsort [info vars w::*]]\n'}
for g,x in G.items():
  for c,t in C.items():
    j='\n' if g=='cmt' or c=='procnl' else '; '
    b=j.join(x)+('\n' if g=='cmt' else '')
    add(f'PK.{c}.{g}',t%b)
# disabling
D={'n':'proc p {x} {set n 41; puts $n; if {$x} {puts "n=$n"}}\np 1\n','e':'proc p {x} {set n 4; set m [expr {$n * 2}]; puts $m; return [expr {$m + $n}]}\nputs [p 1]\n','s':'proc p {x} {set s ab; append s cd; puts $s; set t $s; return "$t$x"}\nputs [p 1]\n','l':'proc p {x} {set l {a b c}; foreach q $l {puts $q}; return [llength $l]}\nputs [p 1]\n','k':'proc p {} {set a 1; set b 2; set c 3; puts $a$b$c; return $b}\nputs [p]\n','i':'proc g {y} {return [expr {$y+1}]}\nproc p {x} {set k 3; set r [g $k]; if {$x} {puts $r} else {puts $k}}\np 1\np 0\n','w':'proc p {n} {set i 0; set s 0; while {$i < $n} {set z 2; incr s $z; incr i}; return $s}\nputs [p 4]\n','top':'set a 5\nset b [expr {$a + 1}]\nputs $b\nputs "$a $b"\n','c':'proc p {x} {set c puts; $c hi; set d $x; if {$d > 1} {$c big}; return $c}\nputs [p 2]\n','sw':'proc p {x} {set m a; switch $m {a {puts A} b {puts B}}; return $m}\nputs [p 1]\n'}
O=['O100','O101','O102','O103','O107','O108','O109','O110','O112','O119','O124','O125','O126']
for d,s in D.items():
  for a in O: add(f'DS.{d}.{a}',s,'--disable',a)
  for a,b in itertools.combinations(O,2): add(f'DS.{d}.{a},{b}',s,'--disable',a+','+b)
  for a in ('O109','O126','O119','O108'): add(f'DO.{d}.{a}',s,'--profile','off','--enable',a)
# renamed builtins
RN={'app':'rename set S\nrename append set\n','proc':'rename set S\nproc set {a b} {return kept}\n','inc':'rename set S\nproc set {n v} {upvar 1 $n x; S x [string length $v]}\n','alias':'rename set S\ninterp alias {} set {} S n\n','late':'proc hook {} {rename set S; proc set {a b} {return kept}}\nhook\n','back':'rename set S\nrename S set\n','ns':'namespace eval w {proc set {a b} {return $b$b}}\n','unk':'rename set S\nproc unknown {args} {return u}\n'}
RB={'a':'S n 41; set n 5; puts $n','b':'S n 41; puts [set n 5]; puts $n','c':'S n 41; set r [set n 5]; puts $r$n','d':'S n 41; set n 5; if {$n == 5} {puts five} else {puts other}','e':'S n 41; set n 5; puts [expr {$n + 1}]','f':'S n 41; set n 5; S n 6; puts $n','g':'S n 41; set n 1; set n 2; set n 3; puts $n','h':'S n 41; foreach q {1 2} {set n $q}; puts $n'}
for r,x in RN.items():
  for b,y in RB.items():
    if r in('back',): y=y.replace('S n','set n')
    if r=='ns': add(f'RN.{r}.{b}',x+'proc w::p {} {'+y.replace('S n','::set n')+'}\nputs [catch {w::p} m]$m\n')
    else:
      add(f'RN.{r}.{b}',x+'proc p {} {'+y+'}\nputs [catch {p} m]$m\n'); add(f'RN.{r}.{b}.top',x+y.replace('; ','\n')+'\n')
# stores that can raise
VA={'div':'[expr {1/$a}]','unset':'$nope','add':'[expr {$a+1}]','inc':'[incr zz2(1) $a]','lidx':'[lindex $a 0]','unk':'[nosuch $a]','sub':'[string index $a $c]','arr':'$a(1)','ok':'[string length $a]','safe':'$a','cat':'"x[expr {1/$a}]"','list':'[list $a $nope]','mod':'[expr {5 % $a}]','llen':'[llength $a]','dbl':'[expr {double($a)}]','ifun':'[g $a]'}
MV={'if':'set b %s; if {$c} {puts $b}; return ok','else':'set b %s; if {$c} {puts z} else {puts $b}; return ok','sw':'set b %s; switch $c {1 {puts $b} default {}}; return ok','two':'set b %s; puts mid; if {$c} {puts $b}; return ok','nest':'set b %s; if {$c} {if {$a ne ""} {puts $b}}; return ok','cat':'set r [catch {set b %s; if {$c} {puts $b}} m]; return $r$m','dead':'set b %s; return ok','ow':'set b %s; set b 2; return $b','loop':'set b %s; foreach q $c {puts $b}; return ok'}
AG={'0,0':'0 0','x,0':'x 0','x,1':'x 1','lst':'"{" 0','n':'3 1','em':'{} 0'}
for a,x in VA.items():
  for m,y in MV.items():
    add(f'MV.{a}.{m}','proc g {x} {if {$x eq "x"} {error bad}; return $x}\nproc f {a c} {'+y%x+'}\n'+''.join(f'puts [catch {{f {z}}} m]$m\n' for z in AG.values()))
# array set etc. on a scalar
AS={'as':'array set k {}','as1':'array set k {a 1}','asv':'array set k $e','el':'set k(1) 2','app':'append k(1) 2','lap':'lappend k(1) 2','inc':'incr k(1)','un':'array unset k','unv':'unset k','gl':'global k','up':'upvar 1 zz k','var':'variable k','asn':'puts [array set k {a 1}]','reg':'regexp a a k(1)','sc':'scan 1 %%d k(1)','fe':'foreach k(1) {1 2} {}','cat':'catch {error x} k(1)','as2':'array set k {}; array set k {b 2}'}
for a,x in AS.items():
  x=x.replace('%%','%')
  for w,y in {'st':'set k 1; %s; puts done; return [array exists k]','c':'set k 1; set r [catch {%s} m]; return $r$m','if':'if {$e eq ""} {set k 1}; %s; return [info exists k]','rd':'set k 1; %s; return $k','two':'set k 1; set k 2; %s; return x','loop':'foreach q {1 2} {set k $q; %s}; return y'}.items():
    add(f'AS.{a}.{w}','proc p {e} {'+y.replace('%s',x)+'}\nputs [catch {p {}} m]$m\nputs [catch {p {z 1}} m]$m\n')
if v>=9:
  for w,y in {'el':'set a(x) 50','as':'array set a {x 50 y 6}','two':'set a(x) 1; set a(y) 2','lit':'set n x; set a($n) 5'}.items():
    for r,z in {'b':'array for {k q} a {lappend r $k $q}','c':'array for {k q} a {incr c}; lappend r $c','n':'array for {k q} a {array for {k2 q2} a {lappend r $k$k2}}','cat':'catch {array for {k q} a {lappend r $k}} m; lappend r $m','v':'set nm a; array for {k q} $nm {lappend r $k $q}','pr':'g a','ow':'array for {k q} a {lappend r $q}; set a(x) 9'}.items():
      add(f'AF.{w}.{r}','proc g {n} {upvar 1 $n b; array for {k q} b {puts $k$q}}\nproc p {} {set c 0; set r {}; '+y+'; '+z+'; return [lsort $r]}\nputs [p]\n')
if v>=8.6:
  TB={'err':'error a','ok':'set zz 1','thr':'throw {A B} msg','ret':'return early','brk':'break','nst':'error [expr {1/0}]'}
  TH={'dash1':'on error {n q} - on ok {} {puts ft}','dash2':'on error {m q} - on ok {n} {puts "k $n"}','dash3':'trap {A} {n} - trap {X} {m} - on error {m2} {puts h}','dash4':'on error {n} - on break {} {puts b}','nod':'on error {n} {puts "e $n"} on ok {} {puts o}','fin':'on error {n} - on ok {} {puts o} finally {puts f}','trp':'trap {A B} {n o} {puts t} on error {m} {puts g}'}
  TA={'p':'puts $n','u':'unset n; puts gone','e':'puts [info exists n]','r':'set r $n; set n 5; puts $r$n'}
  for a,x in TB.items():
    for h,y in TH.items():
      for z,w in TA.items():
        for s,u in {'set':'set n 41; ','no':''}.items():
          b=f'{u}try {{{x}}} {y}\n{w}'
          add(f'TR.{h}.{a}.{z}.{s}','proc p {} {foreach i 1 {'+b+'}}\nputs [catch {p} m]$m\n')
          if a not in('ret','brk'): add(f'TR.{h}.{a}.{z}.{s}.top',b+'\n')
def run(f):
    try: r=subprocess.run([f'/usr/local/bin/tclsh{V}',f],capture_output=True,text=True,timeout=5)
    except subprocess.TimeoutExpired: return 99,'timeout',''
    return r.returncode,r.stdout,r.stderr.split('\n')[0]
def f(a):
    k,(s,o),b=a;p=f't/{V}-{b}-{k.replace(",","_")}.tcl';open(p,'w').write(s);w=run(p)
    if w[0]==99: return k,'skip',w
    if '--profile' not in o: o=['--profile','full']+o
    r=subprocess.run([S+b,'opt',*o,'--dialect','tcl'+V,p],capture_output=True,text=True);assert r.stdout or not s.strip(),(k,r.stderr)
    open(p+'.o','w').write(r.stdout);g=run(p+'.o');return k,('ok' if g==w else 'BAD'),(w,g)
if __name__=='__main__':
    i,n=map(int,sys.argv[1].split('/'))
    for b in sys.argv[2:]:
        I=[(k,s,b) for j,(k,s) in enumerate(P.items()) if j%n==i]
        with ThreadPoolExecutor(8) as e:R=list(e.map(f,I))
        bad=[r for r in R if r[1]=='BAD'];open(f'out-{V}-{b}-{i}of{n}','w').write('\n'.join(map(str,bad)))
        fam={}
        for r in bad: x='.'.join(r[0].split('.')[:2]);fam[x]=fam.get(x,0)+1
        print(V,b,len(P),len(R),'skip',sum(r[1]=='skip' for r in R),'wrong',len(bad),fam)
