proc p {y} {set r 0; switch -- $y a - b {set r AB} default {lappend r d}; puts $r}
p a
p z
