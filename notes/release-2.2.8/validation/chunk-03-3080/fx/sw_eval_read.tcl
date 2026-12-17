proc p {y} {set r 0; switch -- $y {a - b {set r AB} default {eval {puts $r}}}; puts end}
p a
p z
