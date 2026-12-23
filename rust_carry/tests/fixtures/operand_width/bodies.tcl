proc b01 {x} {incr x}
proc b02 {x} {incr x $x}
proc b03 {x} {append x a}
proc b04 {x} {lappend x a}
proc b05 {} {set a(1) 2}
proc b06 {} {incr a(1)}
proc b07 {x} {incr a($x) $x}
proc b08 {x} {append a(1) $x}
proc b09 {x} {lappend a(1) $x}
proc b10 {x} {foo $x}
proc b12 {x} {while {$x} {foo}}
proc b13 {x} {set y $x}
proc b14 {x} {return $a(1)}
proc b15 {} {set i 0}
proc c01 {x} {while {$x} {incr x -1}}
proc c03 {x} {global g}
proc c04 {x} {upvar 1 y z}
proc c06 {x} {unset x}
