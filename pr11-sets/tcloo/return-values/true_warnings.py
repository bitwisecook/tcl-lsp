# true W308: the class is certain, the method is wrong. Compare what 2.2.7, PR 8 and the repair report.
import subprocess,sys
D='oo::class create A {method ping {} {return a}}\noo::class create B {method ping {} {return b}}\n'
B={
'plain':'return [A new]','last':'A new','ifboth':'if {$flag} {return [A new]} else {A new}','ifseq':'if {$flag} {return [A new]}\nA new','var':'set o [A new]\nreturn $o','varlast':'set o [A new]','varlast2':'set o [A new]\nset o',
'cfg':'set o [A new]\n$o ping\nreturn $o','err':'if {$flag} {error x}\nreturn [A new]','errc':'if {$flag} {return -code error x}\nreturn [A new]','errcc':'if {$flag} {return -code error -errorcode {A B} "bad $flag"}\nreturn [A new]',
'evalcfg':'set o [A new]\neval $::cfg\nreturn $o','evall':'eval [list set x 1]\nreturn [A new]','upl':'set o [A new]\nuplevel 1 [list set last $o]\nreturn $o','upv':'upvar 1 last l\nset o [A new]\nset l $o\nreturn $o',
'catch':'if {[catch {set x 1} e]} {return -code error $e}\nreturn [A new]','trye':'try {set o [A new]} on error {e opt} {return -options $opt $e}\nreturn $o','trye2':'try {A new} on error {e opt} {return -options $opt $e}','trf':'try {return [A new]} finally {set x 1}',
'log':'puts -nonewline ""\nreturn [A new]','exp':'set l [list {*}{a b}]\nreturn [A new]','expc':'lappend l {*}{a b}\nreturn [A new]','loop':'foreach x {1 2} {set y $x}\nreturn [A new]','sw':'switch $flag {0 {return [A new]} default {return [A new]}}','swl':'switch $flag {0 {A new} default {A new}}',
'dyn':'if {0} $::cfg\nreturn [A new]','dynf':'foreach x {1} $::cfg\nreturn [A new]','glob':'global g\nset g [A new]\nreturn $g','globq':'set ::g [A new]\nreturn $::g','nsv':'variable g\nset g [A new]\nreturn $g','reuse':'set r [A new]\nset r [A new]\nreturn $r',
'tail':'tailcall A new','lvl':'return -level 1 [A new]','ok':'return -code ok [A new]','dfor':'dict for {k v} {a 1} {set y $v}\nreturn [A new]','time':'time {set x 1}\nreturn [A new]','nse':'namespace eval ::q {variable x 1}\nreturn [A new]','subst':'set x [subst {$flag}]\nreturn [A new]','apply':'apply {{} {return 1}}\nreturn [A new]','word':'puts -nonewline [string range "will return" 0 -1]\nreturn [A new]','worde':'set m "no return"\neval {set z 1}\nreturn [A new]','wordd':'set m "no return"\neval $::cfg\nreturn [A new]','info':'if {[info level] > 100} {return}\nreturn [A new]','emp':'if {$flag} {return ""}\nreturn [A new]','helper':'setup\nreturn [A new]','trace':'set o [A new]\nlassign {1 2} p q\nreturn $o','inst':'global inst\nif {![info exists inst]} {set inst [A new]}\nreturn $inst','instr':'if {$flag} {global x}\nset o [A create ::ob[incr ::n]]\nreturn $o','reg':'set o [A new]\nregister $o\nreturn $o','regn':'set o [A new]\nregister o\nreturn $o','chain':'inner $flag'}
H='set cfg {set zz 1}\nset n 0\nproc setup {} {return 1}\nproc register x {return $x}\nproc inner flag {return [A new]}\n'
bins=dict(a.split('=') for a in sys.argv[1:])
tot={k:[] for k in bins}; tab=[]
def one(n,t):
    f=f'/tmp/w5/tw/{n}.tcl'; open(f,'w').write(t)
    r=subprocess.run(['tclsh8.6',f],capture_output=True,text=True)
    if 'unknown method "pong"' not in r.stderr: print('NOT TRUE',n,r.stderr[:100])
    v=[]
    for k,b in bins.items():
        o=subprocess.run([b,'diag',f],capture_output=True,text=True).stdout
        v.append(sum('W308' in l for l in o.split('\n')))
    return n,v
from concurrent.futures import ThreadPoolExecutor
jobs=[]
for n,b in B.items():
    jobs.append(('p.'+n,D+H+'proc make flag {\n'+b+'\n}\nset o [make 0]\n$o ping\n$o pong\n'))
    jobs.append(('m.'+n,D+H+'oo::class create F {method make flag {\n'+b+'\n}}\nset f [F new]\nset o [$f make 0]\n$o ping\n$o pong\n'))
S={'single':'self method make x {return [my new]}','singlev':'self method make x {set i [my new]\nreturn $i}','unexp':'self unexport new\nself method make x {return [my new]}','oth':'self method help {} {return 1}\nself method make x {return [my new]}','cr':'self method make x {return [my create ::zz]}','fw':'self forward other setup\nself method make x {return [my new]}'}
for n,b in S.items(): jobs.append(('s.'+n,D+H+'oo::class create F {method ping {} {return f}\n'+b+'\n}\nset o [F make 0]\n$o ping\n$o pong\n'))
for n,b in {'fwx':'self forward other setup','unx':'self unexport create','plain':''}.items(): jobs.append(('n.'+n,D+H+'oo::class create F {method ping {} {return f}\n'+b+'\n}\nset o [F new]\n$o ping\n$o pong\n'))
with ThreadPoolExecutor(2) as p: res=list(p.map(lambda j:one(*j),jobs))
print(list(bins)); print([sum(v[i]>0 for _,v in res) for i in range(len(bins))],'of',len(res))
for n,v in res:
    if v[-1]<max(v): print('LOST',n,v)
