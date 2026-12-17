proc p {y} {set r 0; switch -- $y {a - b {set r AB} default {uplevel 0 {lappend r up}}}; puts $r}
p a
p z
