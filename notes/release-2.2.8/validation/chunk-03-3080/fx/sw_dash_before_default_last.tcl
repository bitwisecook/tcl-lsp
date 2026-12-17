proc p {y} {set r 0; switch -- $y {a {set r A} b - default {append r Q}}; puts $r}
p a
p b
p z
