# nested scripts in [...] : who writes, where the [...] stands, what follows; script text known, partly known, unknown
import subprocess,sys,os
from concurrent.futures import ThreadPoolExecutor
S='/Users/jimd/src/tcl-lsp-steward/bin/tcl-';V=os.environ.get('V','8.6');v=float(V);P={}
N={ # nested command that may touch n (41), a(k) (7), l
'ifc':'if {$t} {incr n 2}','ifb':'if {$t} "set n 5"','swv':'switch $t $arms','sws':'switch -glob x$t {x1 {set n 5} default {set n 6}}','fal':'switch $t {0 - 1 {set n 5}}','evs':'eval $s','evl':'eval [list set n 5]','evm':'eval set n 5','evj':'eval {set n} 5','ul':'uplevel 0 $s','ull':'uplevel 0 [list incr n]','ul1':'uplevel 1 {set gg 5}','sb':'subst {x[incr n]y$n}','sbn':'subst -nocommands {x[incr n]y$n}','sbv':'subst $tpl','sbb':'subst -novariables {[set n 5]$n}','arr':'if 1 {set a(k) 5}','arv':'if 1 {set a($t) 5; set a(k) 6}','lap':'foreach q {1 2} {lappend l $q}','lap0':'foreach q {} {lappend l $q; set n 5}','fv':'foreach n {1 2} {}','fv2':'foreach {n q} $l {}','fd':'for {set n 0} {$n < 3} {incr n} {}','wc':'while {[incr n] < 45} {}','tm':'time {incr n} 3','tm0':'time {incr n} 0','deep':'if 1 {eval {catch {foreach q 1 {set n [expr {$n + 1}]}}}}','deep2':'list [if 1 {list [incr n]}] [set n]','pr':'if 1 {bump n}','prg':'if 1 {gset}','shad':'if 1 {myif 1 {set n 5}}','ren':'myif 1 {set n 5}','ctch':'catch {set n 5; error x; set n 6}','cond':'expr {[if 1 {incr n}] + $n}','brk':'foreach q {1 2 3} {if {$q == 2} break; incr n}','cnt':'foreach q {1 2 3} {if {$q == 2} continue; incr n}','un':'if 1 {unset n; set n 8}','gl':'if 1 {global w; set w $n; incr n}','up':'if 1 {upvar 0 n z; set z 5}','mul':'if 1 {set n 5; set m 6; list $n $m}','scan':'if 1 {scan 77 %d n}','reg':'if 1 {regexp {(.)b} ab n}','cmt':'if 1 {# set n 9\n incr n}','ap':'after 0'}
if v>=8.5: N.update({'dw':'dict with d {set n $k}','dfor':'dict for {x n} {a 1 b 2} {}','dfu':'dict for {x y} {a 1 b 2} {incr n $y}','dup':'dict update d k n {incr n}','lass':'if 1 {lassign {3 4} n q}','expa':'eval {*}{{set n 5}}','inaq':'if 1 {apply {{} {upvar 1 n x; set x 5}}}','dfl':'dict filter {a 1 b 2} script {x y} {incr n $y; expr {$y > 1}}'})
if v>=8.6: N.update({'lm':'lmap q {1 2} {incr n $q}','lmv':'lmap n {1 2} {set q $n}','tr':'try {incr n; error x} on error {m2} {incr n 10}','trf':'try {set q $n} finally {set n 5}','trh':'try {error x} on error {n o} {}','dm':'dict map {x y} {a 1} {incr n}'})
C={'put':'puts <[%s]>','arg':'pr2 [%s] $n','two':'puts [list $n [%s] $n]','if':'if {[string length [%s]]} {puts y} else {puts e}','wh':'while {[incr cc] < 3 && [string length [%s]] >= 0} {puts $n}','ret':'set r [%s]; puts $r$n','exp':'puts [expr {$n + [string length [%s]]}]','idx':'set b([string length [%s]]) 1; puts [array names b]','str':'puts "n=$n [%s] n=$n"','lst':'puts [lindex [list [%s]] 0]','sw':'switch -- [string length [%s]] {0 {puts zero} 2 {puts two} default {puts other}}','loop':'foreach u {1 2} {puts $n; set r [%s]}'}
F={'use':'puts $n,$l,$a(k)','fold':'if {$n == 41} {puts same} else {puts diff}; puts [expr {$n * 2}]','ow':'set n 1; puts $n','dead':'return ok','cp':'set n2 $n; incr n; return $n2.$n'}
for n,x in N.items():
  for c,y in C.items():
    for f,z in F.items():
      P[f'{n}.{c}.{f}']='rename_me\n'.replace('rename_me\n','')+'proc myif {c s} {if {$c} {uplevel 1 $s}}\nproc bump {nm} {upvar 1 $nm x; incr x 3}\nproc gset {} {upvar 1 n x; set x 5}\nproc pr2 {x y} {puts $x,$y}\nproc p {t s arms tpl} {set n 41; set l {1 2}; set a(k) 7; set d {k 3}; set cc 0; '+y.replace('%s',x)+'; '+z+'}\nputs [catch {p 1 {set n 5} {1 {incr n}} {[incr n]}} m]:$m\nputs [catch {p 0 {list} {1 {set n 9}} {q}} m]:$m\n'
def tc(p):
    try:r=subprocess.run([f'/usr/local/bin/tclsh{V}',p],capture_output=True,text=True,timeout=6)
    except subprocess.TimeoutExpired:return 99,'',''
    import re;return r.returncode,re.sub(r'[0-9.e-]+ microsec','T microsec',r.stdout),r.stderr.split('\n')[0]
def f(a):
    k,s,b=a;p=f't/{V}-{b}-{k}.tcl';open(p,'w').write(s);w=tc(p)
    if w[0]==99:return k,'skip',w
    r=subprocess.run([S+b,'opt','--profile','full','--dialect','tcl'+V,p],capture_output=True,text=True);assert r.stdout,(k,r.stderr)
    open(p+'.o','w').write(r.stdout);g=tc(p+'.o');return k,('ok' if g==w else 'BAD'),(w,g)
if __name__=='__main__':
    i,n=map(int,sys.argv[1].split('/'))
    for b in sys.argv[2:]:
        I=[(k,s,b) for j,(k,s) in enumerate(P.items()) if j%n==i]
        with ThreadPoolExecutor(8) as e:L=list(e.map(f,I))
        bad=[r for r in L if r[1]=='BAD'];open(f'out-{V}-{b}-{i}of{n}','w').write('\n'.join(map(str,bad)));fam={}
        for r in bad:x=r[0].split('.')[0];fam[x]=fam.get(x,0)+1
        print(V,b,len(P),len(L),'skip',sum(r[1]=='skip' for r in L),'wrong',len(bad),fam)
