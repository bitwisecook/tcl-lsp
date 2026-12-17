proc p {y} {set r 0; set r 1; switch -- $y {a - b {set r AB} default {incr r 3}}; puts $r}
p a
p z
