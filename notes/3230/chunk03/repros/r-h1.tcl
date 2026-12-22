proc p {x} {set n 41; if {$x} {while {[info exists n]} {puts e; break}; set y [incr n]; puts $y}}
p 0
p 1
