proc p {x} {set n 41; if {$x} {set y [incr n]; puts $y}; catch {set y [incr n]; error x}; puts $y}
p 0
p 1
