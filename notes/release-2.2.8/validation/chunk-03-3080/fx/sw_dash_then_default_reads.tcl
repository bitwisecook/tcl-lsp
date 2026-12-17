proc p {y} {set r 0; switch -- $y {a - b {set r AB} c - default {incr r 7}}; puts $r}
p a
p b
p c
p d
