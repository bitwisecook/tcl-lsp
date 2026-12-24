rename incr plus
proc p {x} {set n 41; if {$x} {while {[plus n] < 50} {}; puts $n}}
p 0
p 1
