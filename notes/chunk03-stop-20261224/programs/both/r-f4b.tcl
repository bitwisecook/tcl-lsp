proc p {x} {set n 41; if {$x} {puts $n}; set y [incr n]; puts $y}
p 0
p 1
