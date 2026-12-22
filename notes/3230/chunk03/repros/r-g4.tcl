rename incr plus
proc p {x} {set i 2; while {[plus i -1]} {set n 41; if {[plus n]} {puts $n}}}
p 0
p 1
