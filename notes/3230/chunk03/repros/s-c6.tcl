rename incr plus
proc p {x} {set n 41; if {$x} {set y [plus n]; puts $n} else {puts $n}}
p 0
p 1
