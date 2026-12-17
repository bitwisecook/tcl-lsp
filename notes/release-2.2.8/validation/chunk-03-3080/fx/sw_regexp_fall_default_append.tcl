proc p {y} {set r 0; switch -regexp -- $y {^a - ^b {set r AB} default {append r d}}; puts $r}
p a1
p b1
p c1
p zz
