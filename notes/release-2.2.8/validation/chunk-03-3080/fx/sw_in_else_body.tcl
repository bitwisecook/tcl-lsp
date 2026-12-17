proc p {c y} {set r 0; if {$c} {set r C} else {switch -- $y {a - b {set r AB} default {lappend r d}}}; puts $r}
p 1 a
p 0 a
p 0 z
