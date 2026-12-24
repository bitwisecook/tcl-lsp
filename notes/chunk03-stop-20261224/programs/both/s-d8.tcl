rename incr plus
proc p {x} {set n 41; if {$x} {set y [expr {[plus n] + 1}]; puts $y} else {puts $n}}
p 0
p 1
