rename incr plus
proc p {x} {set n 41; if {$x} {puts $n}; while {[plus n]} {break}; puts z}
p 0
p 1
