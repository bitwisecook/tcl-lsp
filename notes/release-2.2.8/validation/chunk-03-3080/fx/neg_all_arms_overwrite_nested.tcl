proc p {x y} {set r 0; switch -- $x {a {switch -- $y {1 {set r 1} default {set r 2}}} default {set r 3}}; puts $r}
p a 1
p a 2
p z 1
