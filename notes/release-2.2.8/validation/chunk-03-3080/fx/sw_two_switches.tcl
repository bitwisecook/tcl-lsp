proc p {y} {set r 0; switch -- $y {a - b {set r 1} default {lappend r d}}; switch -- $y {a - b {set r 2} default {append r 3}}; puts $r}
p a
p z
