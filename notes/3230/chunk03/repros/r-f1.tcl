rename incr plus
proc p {x} {set i 3; set n 41; if {$x} {while {[plus i -1]} {set y [plus n]}; puts $n}}
p 0
p 1
