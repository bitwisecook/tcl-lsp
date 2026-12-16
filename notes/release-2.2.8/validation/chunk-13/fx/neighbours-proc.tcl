# Neighbouring codegen: append, lappend, set (and info exists) with computed names.
proc app {name} {set s ab; return [append $name cd]}
proc appel {name} {set a(k) x; set r [append ${name}(k) y z]; list $r $a(k)}
proc appnew {name} {return [list [append $name q] [info exists brand]]}
proc lap {name} {set l {1 2}; return [lappend $name 3]}
proc lapel {name} {set a(k) {}; set r [lappend ${name}(k) p q]; list $r $a(k)}
proc lapnew {name} {set r [lappend $name z]; list $r [set $name]}
proc setv {name} {set n 1; set r [set $name 7]; list $r $n}
proc setread {name} {set n 9; return [set $name]}
proc setel {name} {set a(k) 1; set r [set ${name}(k) 8]; list $r $a(k)}
proc setelread {name} {set a(k) 3; return [set ${name}(k)]}
proc bareapp {name} {set s a; append $name b; lappend $name c; set $name}
proc globalapp {} {set nm ::gs; list [append $nm x] [lappend $nm y] [set $nm]}
proc ie {name} {set n 1; return [info exists $name]}
proc ieel {name} {set a(k) 1; return [list [info exists ${name}(k)] [info exists ${name}(z)]]}
proc litapp {} {set s ab; return [list [append s cd] [lappend s e] [set s] [set s f]]}
proc literr {} {set a(k) 1; return [catch {append a x} r]}
proc apperr {name} {set a(k) 1; return [list [catch {append $name x} r] $r]}
proc laperr {name} {set a(k) 1; return [list [catch {lappend $name x} r] $r]}
proc seterr {name} {set a(k) 1; return [list [catch {set $name x} r] $r]}
proc setreaderr {name} {return [list [catch {set $name} r] $r]}
set ::gs g
foreach call {
    {app s} {appel a} {appnew brand} {lap l} {lapel a} {lapnew fresh} {setv n} {setread n}
    {setel a} {setelread a} {bareapp s} globalapp {ie n} {ie zz} {ieel a} litapp literr
    {apperr a} {laperr a} {seterr a} {setreaderr nothere}
} {
    set status [catch $call result]
    puts [list $call $status $result]
}
