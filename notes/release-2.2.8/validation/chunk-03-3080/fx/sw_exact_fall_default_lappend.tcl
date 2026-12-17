proc p {y} {set r 0; switch -exact -- $y {a - b {set r AB} c {set r C} default {lappend r d}}; puts $r}
p a
p b
p c
p zz
