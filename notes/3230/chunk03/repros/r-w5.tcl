rename incr plus
proc p {x} {set n 41; catch {puts [plus n]; error x}; puts $n}
p 0
p 1
