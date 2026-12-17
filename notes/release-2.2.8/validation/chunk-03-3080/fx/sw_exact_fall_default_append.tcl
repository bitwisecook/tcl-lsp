proc p {y} {set r 0; switch -exact -- $y {a - b {set r AB} default {append r d}}; puts $r}
p a
p b
p c
p zz
