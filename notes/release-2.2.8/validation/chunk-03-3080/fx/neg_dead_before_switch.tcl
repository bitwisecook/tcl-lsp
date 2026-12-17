proc p {y} {set r 0; set r 1; switch -- $y {a - b {puts AB} default {puts D}}; puts $r}
p a
p z
