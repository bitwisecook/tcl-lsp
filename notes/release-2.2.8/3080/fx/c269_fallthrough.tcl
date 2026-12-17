proc p {y} {set r 0; switch -- $y {y - z {set r YZ} default {lappend r d}}; puts $r}
p w
p y
p z
