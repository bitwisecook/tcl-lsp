proc p {y} {set r 0; switch -- $y {a - b - c - d {set r X} default {lappend r d}}; puts $r}
p a
p c
p d
p e
