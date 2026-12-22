proc p {x} {set n 41; if {$x} {puts $n}; while {[incr n]} {break}; puts z}
p 0
p 1
