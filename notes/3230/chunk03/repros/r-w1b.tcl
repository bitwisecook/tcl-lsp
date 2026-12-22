proc p {x} {set n -3; if {$x} {while {[incr n]} {}; puts $n}}
p 0
p 1
