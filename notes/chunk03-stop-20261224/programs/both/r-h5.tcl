proc p {x} {set n 41; if {$x} {set y [incr n]; puts $y}; while {[info exists n]} {puts e; break}}
p 0
p 1
