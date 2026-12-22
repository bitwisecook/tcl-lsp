rename incr plus
proc p {x} {set n 41; if {$x} {puts $n}; catch {set y [plus n]; error x}; puts $y}
p 0
p 1
