proc p {y} {set r 0; switch -- $y {a - b {set r AB} c {set r C} default {set r D}}; puts $r}
p a
p c
p z
