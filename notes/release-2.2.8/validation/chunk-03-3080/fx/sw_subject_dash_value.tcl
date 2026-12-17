proc p {y} {set r 0; switch -- $y {-x - -y {set r XY} default {lappend r d}}; puts $r}
p -x
p -y
p -z
