proc p {y} {set r 0; switch -- $y {a {set r A} b - c {lappend r bc} d {set r D}}; puts $r}
p a
p b
p c
p d
p e
