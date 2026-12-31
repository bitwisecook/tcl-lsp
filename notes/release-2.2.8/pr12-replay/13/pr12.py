import qlib
P=qlib.P
import issues, loops
B=['puts "$prev $i"; set prev $i','if {[info exists last]} {puts $last}; set last $i','incr n; lappend l $n; puts $l','append s $i; puts $s','if {$first} {puts F; set first 0}; puts $i','set t $i; puts $t','if {$i eq "a"} {set prev Q}; puts $prev','set w [string length $i]; puts $w$prev','lassign [list $prev $i] a b; puts $a; set prev $b']
LO=[('foreach i {a b c} {','}'),('dict for {i j} {a 1 b 2 c 3} {','}'),('lmap i {a b c} {','}'),('for {set i 0} {$i < 3} {incr i} {','}'),('set i 0; while {[incr i] < 4} {','}'),('foreach j {1 2} {foreach i {a b} {','}}'),('foreach i {a b c} {if {$i ne "z"} {','}}')]
n=0
for b in B:
    for o,c in LO:
        s='set prev none; set n 0; set l {}; set s {}; set first 1\n%s\n    %s\n%s\n'%(o,b.replace('; ','\n    '),c)
        n+=1; P[f'lo_{n:03}t']=s; P[f'lo_{n:03}p']='proc f {} {\n'+s+'}\nf\n'
N=['puts [g]$x','puts [g]x','puts "<[g]>"','if {$x} {puts "<[g]>"}','puts [expr {"[g]a" eq "ga"}]','catch {puts [g]b}','puts [namespace current]','puts <[namespace current]>','namespace eval b {puts [namespace current]}','proc h {} {puts h}','puts [info commands g]','puts [namespace which g]','puts [string length $x]','puts [llength [list a $x]]','puts [namespace tail a::$x]','rename g gg','puts [time {puts $x}]x','foreach q {1 2} {puts $x}','apply {y {puts [namespace current]$y}} $x','interp alias {} zz {} puts','oo::class create C','puts [info procs]','puts [lsort -command k {b a}]','after 0 g','puts [k 1 2]x']
for i,b in enumerate(N):
  for pre in ('','proc g {} {return GLOBAL}\n'):
    P[f'nx_{i:02}{"g" if pre else "n"}']=pre+'namespace eval a {\n    proc g {} {return g}\n    proc k {x y} {string compare $x $y}\n    proc f {x} { %s }\n}\na::f 1\nputs [info commands h][info commands C]\nupdate\n'%b
