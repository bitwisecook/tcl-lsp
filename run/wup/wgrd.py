"""wgrd: `info exists` guards (and unguarded reads) after something that may unset b. python3 wgrd.py 8.6 NEW OLD...   Truth: tclsh, c = 0 and 1. never = no read fails."""
import sys,re,subprocess,itertools,os,collections
from concurrent.futures import ThreadPoolExecutor
V,*B=sys.argv[1:];D=f'/tmp/r/wgrd{V}';os.makedirs(D,exist_ok=True)
U={'drop':'drop','dropup':'dropn b','dropcat':'catch {drop}','dropif':'dropif $c','un':'unset -nocomplain b','upl':'uplevel #0 {unset -nocomplain ::b}','upll':'uplevel #0 [list unset -nocomplain ::b]','ev':'eval [list unset -nocomplain b]','brk':'set q [drop]','loop':'foreach i {1 2} {drop}','if':'if {$c} {drop}','two':'drop; dropn b','dropset':'drop; set b 2','setdrop':'set b 1; drop','none':''}
R={'if':'if {[info exists b]} {puts $b}','tern':'puts [expr {[info exists b] ? $b : 0}]','and':'set r [expr {[info exists b] && $b ne {}}]','ret':'if {![info exists b]} {return none}\n puts $b','els':'if {![info exists b]} {puts n} else {puts $b}','or':'if {![info exists b] || $b eq {}} {puts e}','setif':'if {![info exists b]} {set b 0}\n puts $b','cat':'if {[catch {set b} v]} {puts n} else {puts $v}','two':'if {[info exists b]} {puts $b}\n if {[info exists b]} {puts $b}','nest':'if {$c eq 0} {if {[info exists b]} {puts $b}}','qual':'if {[info exists ::b]} {puts $::b}','var':'set e [info exists b]\n if {$e} {puts $b}','names':'if {[llength [info vars b]]} {puts $b}','wh':'while {[info exists b]} {puts $b; unset b}','bare':'puts $b','bareq':'puts "[set b]"','wrong':'if {[info exists z]} {puts $z}\n puts $b','neg':'if {![info exists b]} {puts $b}','after':'if {[info exists b]} {puts $b}\n puts $b','redrop':'if {[info exists b]} {drop; puts $b}'}
H='proc drop {} {unset -nocomplain ::b}\nproc dropn {n} {upvar 1 $n v; unset -nocomplain v}\nproc dropif {c} {if {$c} {unset -nocomplain ::b}}\n'
def P(pl,u,r):
    b='\n'.join(' '+x for x in (u+'\n'+r).split('\n') if x.strip())
    T='package require tcltest\n'
    return H+{'top':b,'proc':f'proc p {{c}} {{\n global b\n{b}\n}}\np $c','local':f'proc p {{c}} {{\n{b}\n}}\np $c','tst':T+f'tcltest::test a {{}} -body {{\n{b}\n}}','tstset':T+f'set b 1\ntcltest::test a {{}} -body {{\n{b}\n}}','old':T+f'tcltest::test a x {{\n{b}\n}} {{}}','setup':T+f'tcltest::test a {{}} -setup {{\n {u}\n}} -body {{\n {r}\n}}','clean':T+f'tcltest::test a {{}} -body {{\n {u}\n}} -cleanup {{\n {r}\n}}','tproc':T+f'tcltest::test a {{}} -body {{\n proc p {{c}} {{\n global b\n{b}\n }}\n p $c\n}}','tns':T+f'namespace import tcltest::*\nforeach k 1 {{\ntest a-$k {{}} -body {{\n{b}\n}} -result *\n}}'}[pl]+'\n'
S={f'{pl}.{u}.{r}':P(pl,U[u],R[r]) for pl,u,r in itertools.product(['top','proc','local','tst','tstset','old','setup','clean','tproc','tns'],U,R)};K=sorted(S)
for k in K:open(f'{D}/{k}.tcl','w').write(S[k])
open(f'{D}/drv','w').write('''foreach f [lrange $argv 1 end] {
 set r {}
 foreach c {0 1} {set i [interp create]; interp eval $i [list set c $c]; interp eval $i {package require tcltest; rename puts _p; set o {}; proc puts args {append ::o [lindex $args end]}; namespace eval tcltest {proc puts args {append ::o [lindex $args end]}}}
  set e [catch {interp eval $i [list source [lindex $argv 0]/$f.tcl]} m]; append m [interp eval $i {set ::o}]
  lappend r [expr {[string match {*can't read "b": no such*} $m] ? "T" : $e == 1 ? "E" : "N"}]; interp delete $i}
 puts [list $f $r]
}''')
T={}
def tr(L):
    o=subprocess.run(['/tmp/steward/bin/tclsh'+V,D+'/drv',D]+L,capture_output=True,text=True);assert o.returncode==0,o.stderr;return o.stdout.splitlines()
def go(a):
    b,L=a;o=subprocess.run([f'/home/user/bin/tcl-{b}','diag','--dialect','tcl'+V]+[f'{D}/{k}.tcl' for k in L],capture_output=True,text=True);assert 'diagnostics=' in o.stderr
    return b,re.findall(r"/([\w.-]+)\.tcl:\d+:\d+: \w+ +W210 +Variable '(?:::)?b'",o.stdout)
G={}
with ThreadPoolExecutor(3) as e:
    for x in e.map(tr,[K[i:i+150] for i in range(0,len(K),150)]):
        for l in x:k,r=l.split(' ',1);T[k]='error' if 'E' in r else 'true' if 'N' not in r else 'some' if 'T' in r else 'never'
    for b,l in e.map(go,[(b,K[i:i+200]) for b in B for i in range(0,len(K),200)]):G.setdefault(b,set()).update(l)
print(V,len(K),dict(collections.Counter(T.values())))
for b in B:print(b,{t:sum(T[k]==t and k in G[b] for k in K) for t in('true','some','never','error')})
n=B[0]
for o in B[1:]:
    for t,a,b,w in(('true',G[o],G[n],'LOST'),('some',G[o],G[n],'LOST'),('true',G[n],G[o],'GAINED'),('never',G[n],G[o],'NEW FALSE'),('never',G[o],G[n],'FALSE GONE')):
        x=[k for k in K if T[k]==t and k in a-b];c=[dict(collections.Counter(k.split('.')[i] for k in x).most_common(20)) for i in range(3)]
        print(f'{n} against {o}: {t} {w} {len(x)}',*c,x[:int(os.environ.get('SHOW',6))] if w!='GAINED' else '')
