proc p {y} {set r $y; set r $y; switch -- $y {a - b {puts AB} default {puts D}}; puts $r}
p a
p z
