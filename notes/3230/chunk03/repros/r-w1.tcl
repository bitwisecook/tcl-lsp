rename incr plus
proc p {x} {set n -3; if {$x} {while {[plus n]} {}; puts $n}}
p 0
p 1
