proc p {y} {set r 0; switch -exact -- $y {a - b {set r 5} default {incr r 3}}; puts $r}
p a
p b
p c
p zz
