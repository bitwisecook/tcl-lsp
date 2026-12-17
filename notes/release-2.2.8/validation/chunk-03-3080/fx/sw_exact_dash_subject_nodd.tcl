proc p {y} {set r 0; switch -exact $y {a {set r A} default {incr r 3}}; puts $r}
p a
p b
