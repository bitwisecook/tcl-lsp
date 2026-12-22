proc p {x} {set i 3; set n 41; if {$x} {while {[incr i -1]} {set y [incr n]}; puts $n}}
p 0
p 1
