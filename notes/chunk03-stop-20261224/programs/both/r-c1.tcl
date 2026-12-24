rename incr plus
proc p {x} {set n 41; if {$x} {set m 1}; puts [plus m]; puts [expr {[plus n]+$n}]}
p 0
p 1
