proc p {x} {set n 41; if {$x} {puts $n}; catch {set y [incr n]; error x}; puts $y}
p 0
p 1
