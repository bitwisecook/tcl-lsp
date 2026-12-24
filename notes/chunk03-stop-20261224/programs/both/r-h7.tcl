proc p {x} {set n 41; if {$x} {set y [incr n]; puts $y}; while {[incr n] < 5 && 1} {}; catch {set y [append n z]; error x}; puts $y}
p 0
p 1
