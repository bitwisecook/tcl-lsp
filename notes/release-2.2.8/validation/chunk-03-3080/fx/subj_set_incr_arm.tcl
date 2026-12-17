proc p {y} {set r 0; switch -- [set r $y] {a {set r A} default {incr r}}; puts $r}
p 1
p a
