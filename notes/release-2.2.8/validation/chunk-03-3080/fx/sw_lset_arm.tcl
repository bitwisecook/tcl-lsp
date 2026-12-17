proc p {y} {set r {a b c}; switch -- $y {a - b {set r {}} default {lset r 1 Q}}; puts $r}
p a
p z
