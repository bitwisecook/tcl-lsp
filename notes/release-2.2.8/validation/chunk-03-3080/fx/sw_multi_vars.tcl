proc p {y} {set r 0; set s 0; switch -- $y {a - b {set r AB} c - d {set s CD} default {lappend r $s}}; puts "$r $s"}
p a
p c
p z
