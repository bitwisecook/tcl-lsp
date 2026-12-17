proc p {x y} {set r 0; switch -- $x {a - b {switch -- $y {1 - 2 {set r 12} default {lappend r in}}} default {set r D}}; puts $r}
p a 1
p a 3
p b 2
p c 1
