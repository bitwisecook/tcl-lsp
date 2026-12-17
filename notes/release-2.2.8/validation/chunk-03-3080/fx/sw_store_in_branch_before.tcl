proc p {c y} {if {$c} {set r 1} else {set r 2}; switch -- $y {a - b {set r AB} default {incr r 3}}; puts $r}
p 1 a
p 1 z
p 0 z
