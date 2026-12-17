proc p {y} {set r 0; switch -- $y {a - default {set r X} b {set r B}}; puts $r}
p a
p b
p c
