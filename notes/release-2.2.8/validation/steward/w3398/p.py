import sys,itertools;sys.path.insert(0,'../w299')
import val
ops=['<','>','<=','>=','==','!=','eq','ne','-','/','%','&','|','^','&&','||','+','*']
pairs={'lit':('$d(a)','$d(b)'),'same':('$d(a)','$d(a)'),'var':('$d($i)','$d($j)'),'samevar':('$d($i)','$d($i)'),
 'cmd':('$d([incr k])','$d([incr k])'),'mix':('$d(a)','$d($j)'),'other':('$d(a)','$e(a)'),'scal':('$x','$x'),'two':('$x','$y'),
 'brace':('${d(a)}','$d(b)'),'comma':('$d(a,$i)','$d(a,$j)'),'ns':('$::g(a)','$::g(b)')}
pre={'proc':'','up':'upvar 1 D d\n','glob':'global d\n'}
P={}
for (pn,(l,r)),(fn,f) in itertools.product(pairs.items(),pre.items()):
    for half in (0,1):
        b=''
        for o in ops[half*9:half*9+9]:
            b+=f' puts "{o} [expr {{{l} {o} {r}}}]"\n if {{{l} {o} {r}}} {{puts y}} else {{puts n}}\n'
            b+=f' puts [expr {{{l} {o} {r} ? 1 : 2}}]\n'
        P[f'{pn}.{fn}.{half}']=f'''set ::g(a) 3
set ::g(b) 9
proc f {{n}} {{
 {f} set i a; set j b; set k 0
 set d(b) 9; set d(a) [expr {{$n % 7}}]
 set d(1) 4; set d(2) $n; set d(a,a) $n; set d(a,b) 5
 for {{set q 3}} {{$q<80}} {{incr q}} {{set d($q) [expr {{$q*$q%11+1}}]}}
 set e(a) [expr {{$n+2}}]; set x $n; set y [expr {{$n+1}}]
{b}}}
f 3'''
P['cal']='proc c {v} {upvar 1 $v date\n if { $date(DAY_OF_WEEK) < $date(FIRST_DAY_OF_WEEK) } {return 1}\n return 0}\nset q(DAY_OF_WEEK) 1\nset q(FIRST_DAY_OF_WEEK) 4\nputs [c q]'
P['while']='proc w {} {set p(i) 0; set p(n) 4; while {$p(i) < $p(n)} {puts $p(i); incr p(i)}; for {set p(j) 0} {$p(j)!=$p(n)} {incr p(j)} {puts j$p(j)}}\nw'
P['swap']='proc s {} {foreach {t(x) t(y)} {1 2 3 3 5 4} {if {$t(x)>$t(y)} {puts gt} elseif {$t(x)==$t(y)} {puts eq} else {puts lt}}}\ns'
import os
val.go(P,sys.argv[1:],('8.4','8.6','9.0','9.1') if not os.environ.get('V') else os.environ['V'].split())
