proc p {y} {set r 0; switch -- $y {a - b "set r AB" default "incr r 4"}; puts $r}
p a
p z
