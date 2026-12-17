# min 8.5
proc p {y} {set r {k 1}; switch -- $y {a - b {set r {}} default {dict set r k 2}}; puts $r}
p a
p z
