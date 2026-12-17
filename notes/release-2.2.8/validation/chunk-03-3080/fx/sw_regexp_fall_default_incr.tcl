proc p {y} {set r 0; switch -regexp -- $y {^a - ^b {set r 5} default {incr r 3}}; puts $r}
p a1
p b1
p c1
p zz
