proc p {x y z} {set r 0; switch -- $x {a - b {switch -- $y {c - d {switch -- $z {e {set r E} default {lappend r deep}}} default {set r Y}}} default {set r X}}; puts $r}
p a c e
p a c f
p b d f
p a z z
p z z z
