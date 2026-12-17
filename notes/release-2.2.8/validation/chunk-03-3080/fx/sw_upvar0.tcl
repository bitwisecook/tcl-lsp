proc p {y} {set r 0; switch -- $y {a - b {set r AB} default {upvar 0 r alias; lappend alias u}}; puts $r}
p a
p z
