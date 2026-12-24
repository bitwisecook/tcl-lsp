# helpers that reach a caller's local through a computed name, `my`, a [uplevel] substitution, or an iRule `call`
import subprocess,sys,os
from concurrent.futures import ThreadPoolExecutor
S='/Users/jimd/src/tcl-lsp-steward/bin/tcl-';V=os.environ.get('V','8.6')
P={}
HELP={ # name: (definitions, call) ; the helper reads or writes caller's k
'cvar':('proc g {} {set c uplevel; $c 1 {puts [info exists k]}}','g'),
'cvarset':('proc g {} {set c uplevel; return [$c 1 {set k}]}','puts [g]'),
'cupv':('proc g {n} {set c upvar; $c 1 $n z; puts $z}','g k'),
'cupvw':('proc g {n} {set c upvar; $c 1 $n z; set z 9}','g k'),
'cif':('proc g {f} {if {$f} {set c uplevel} else {set c list}; $c 1 {puts $k}}','g 1'),
'carg':('proc g {c} {$c 1 {puts $k}}','g uplevel'),
'cexp':('proc g {} {set c up; append c level; $c 1 {puts $k}}','g'),
'clst':('proc g {} {set c [list uplevel 1]; eval $c {{puts $k}}}','g'),
'ret':('proc g {} {return [uplevel 1 {set k}]}','puts [g]'),
'retq':('proc g {} {return "x[uplevel 1 {set k}]y"}','puts [g]'),
'retl':('proc g {} {return [uplevel 1 [list set k]]}','puts [g]'),
'rete':('proc g {} {return [uplevel 1 {expr {$k+1}}]}','puts [g]'),
'retif':('proc g {} {if {[uplevel 1 {info exists k}]} {return y}; return n}','puts [g]'),
'retwh':('proc g {} {set i 0; while {[uplevel 1 {info exists k}] && $i<2} {incr i}; return $i}','puts [g]'),
'retb':('proc g {b} {return [uplevel 1 $b]}','puts [g {set k}]'),
'retsw':('proc g {} {switch [uplevel 1 {set k}] {7 {return seven} default {return other}}}','puts [g]'),
'retfe':('proc g {} {set r {}; foreach q [uplevel 1 {set k}] {lappend r $q}; return $r}','puts [g]'),
'retnest':('proc g {} {return [string length [uplevel 1 {set k}]]}','puts [g]'),
'two':('proc g2 {} {return [uplevel 2 {set k}]}\nproc g {} {return [g2]}','puts [g]'),
'upsub':('proc g {n} {return [uplevel 1 [list set $n]]}','puts [g k]'),
'wr':('proc g {} {return [uplevel 1 {incr k}]}','puts [g]'),
'wrc':('proc g {} {if {[uplevel 1 {set k 3}] > 2} {return a}; return b}','puts [g]'),
'cat':('proc g {} {catch {uplevel 1 {set k}} v; return $v}','puts [g]'),
'ren':('rename uplevel up1\nproc g {} {return [up1 1 {set k}]}','puts [g]'),
}
CALL={'plain':'%s','ifb':'if {[clock seconds] > 5} {%s}','cat':'catch {%s}','loop':'foreach q {1 2} {%s}','evl':'eval {%s}','sw':'switch a {a {%s}}'}
CTX={'dead':'proc f {n} {set k $n; %s; return x}\nputs [catch {f 7} m]$m','lit':'proc f {} {set k 7; %s; return x}\nputs [f]','use':'proc f {} {set k 7; %s; set k 8; return $k}\nputs [f]','after':'proc f {} {set k 7; %s; return $k}\nputs [f]','cond':'proc f {} {set k 7; %s; if {$k == 7} {return same}; return diff}\nputs [f]','top':'set k 7\n%s\nset k 5','rec':'proc f {n} {set k $n; if {$n == 0} {%s; return x}; f [expr {$n-1}]}\nputs [f 2]','br':'proc f {n} {if {$n} {set k 7} else {set k 8}; %s; return x}\nputs [f 1][f 0]'}
for h,(d,c) in HELP.items():
  for w,t in CALL.items():
    for x,y in CTX.items(): P[f'T.{h}.{w}.{x}']=d+'\n'+y.replace('%s',t%c)+'\n'
METH={'upv':('method g {v} {upvar 1 $v z; puts $z}','g k'),'upl':('method g {} {upvar 1 k z; puts [info exists z]}','g'),'lev':('method g {} {uplevel 1 {puts [info exists k]}}','g'),'wr':('method g {v} {upvar 1 $v z; incr z}','g k'),'ret':('method g {} {return [uplevel 1 {set k}]}','g'),'two':('method h {v} {upvar 1 $v z; return $z}\n method g {v} {upvar 1 $v z; my h z}','g k'),'fwd':('method g {v} {upvar 1 $v z; puts $z}\n forward w my g','w k')}
if V not in('8.4','8.5'):
  for h,(d,c) in METH.items():
    for how,p in {'my':'my %s','self':'[self] %s','myset':'set r [my %s]; puts $r','myc':'set m my; $m %s','mycat':'catch {my %s} r; puts $r'}.items():
      for x,y in {'dead':'set k $n; %s; return x','use':'set k $n; %s; set k 8; return $k','after':'set k 7; %s; return $k','cond':'set k 7; %s; if {$k == 7} {return same}; return diff'}.items():
        P[f'M.{h}.{how}.{x}']='oo::class create A {\n '+d+'\n method f {n} {'+y.replace('%s',p%c)+'}\n}\nputs [catch {[A new] f 2} m]$m\n'
        P[f'M.{h}.{how}.{x}.sub']='oo::class create B {\n '+d+'\n}\noo::class create A {superclass B\n method f {n} {'+y.replace('%s',p%c)+'}\n}\nputs [catch {[A new] f 2} m]$m\n'
# iRules
PR={'rd':'proc p {n} { upvar 1 $n x; log local0. $x }','wr':'proc p {n} { upvar 1 $n x; set x blue }','inc':'proc p {n} { upvar 1 $n x; append x z }','both':'proc p {n} { upvar 1 $n x; log local0. $x; set x new }','lev':'proc p {n} { uplevel 1 [list log local0. $n] ; uplevel 1 {log local0. $d} }','two':'proc q {n} { upvar 1 $n y; log local0. $y; set y w }\nproc p {n} { upvar 1 $n x; call q x }','ie':'proc p {n} { upvar 1 $n x; if {[info exists x]} { log local0. yes } else { log local0. no } }','ret':'proc p {n} { upvar 1 $n x; return "r$x" }'}
CL={'c':'call p d','sub':'set r [call p d]; log local0. $r','cat':'catch {call p d}','if':'if {[call p d] ne ""} { log local0. t }','name':'set q p; call $q d','nameif':'if {[HTTP::uri] eq "/u1"} { set q p } else { set q p2 }; call $q d','namestr':'set q [string range "xp" 1 end]; call $q d','vn':'set nm d; call p $nm','rule':'eval {call p d}'}
AF={'none':'','log':'log local0. "a $d"','cond':'if {$d eq "red"} { log local0. one } else { log local0. two }','ow':'set d z; log local0. $d'}
for h,d in PR.items():
  for c,t in CL.items():
    for a,z in AF.items():
      pre=d+'\nproc p2 {n} { log local0. $n }\n'
      P[f'I.{h}.{c}.{a}.same']=pre+'when HTTP_REQUEST {\n    set d red\n    %s\n    %s\n}\n'%(t,z)
      P[f'I.{h}.{c}.{a}.ev']=pre+'when CLIENT_ACCEPTED {\n    set d red\n}\nwhen HTTP_REQUEST {\n    %s\n    %s\n}\n'%(t,z)
      P[f'I.{h}.{c}.{a}.back']='when HTTP_REQUEST {\n    set d red\n    if {[HTTP::uri] ne "/u2"} {\n        %s\n    }\n    %s\n}\n'%(t,z)+pre
def run(f,i):
    r=subprocess.run(['/usr/local/bin/tclsh'+('8.4' if i else V)]+(['h.tcl'] if i else [])+[f],capture_output=True,text=True,timeout=20);return r.returncode,r.stdout,r.stderr.split('\n')[0]
def f(a):
    k,s,b=a;i=k[0]=='I';p=f't/{V}-{b}-{k}.tcl';open(p,'w').write(s);w=run(p,i)
    if w[0]: return k,'skip',w
    o=subprocess.run([S+b,'opt','--profile','full','--dialect','f5-irules' if i else 'tcl'+V,p],capture_output=True,text=True).stdout.split('\n\n\n# ---')[0]
    open(p+'.o','w').write(o);g=run(p+'.o',i);return k,('ok' if g==w else 'BAD'),(w,g)
if __name__=='__main__':
    i,n=map(int,sys.argv[1].split('/'));g=os.environ.get('G','TMI')
    for b in sys.argv[2:]:
        I=[(k,s,b) for j,(k,s) in enumerate([x for x in P.items() if x[0][0] in g]) if j%n==i]
        with ThreadPoolExecutor(8) as e:R=list(e.map(f,I))
        bad=[r for r in R if r[1]=='BAD'];open(f'out-{V}-{b}-{g}-{i}of{n}','w').write('\n'.join(map(str,bad)))
        fam={}
        for r in bad: x=r[0].split('.');x='.'.join(x[:3] if x[0]!='T' else x[:2]);fam[x]=fam.get(x,0)+1
        sk={'.'.join(r[0].split('.')[:2]) for r in R if r[1]=='skip'}
        print(V,b,g,len(R),'run',sum(r[1]!='skip' for r in R),'wrong',len(bad),fam,'skip',sk)
