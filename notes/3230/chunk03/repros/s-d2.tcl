rename incr plus
proc p {x} {set n 41; if {$x} {puts $n}; set y [plus n]; puts $y}
p 0
p 1
