rename incr plus
proc p {x} {set n -3; if {$x} {for {set i 0} {[plus n]} {plus i} {}; puts $n}}
p 0
p 1
