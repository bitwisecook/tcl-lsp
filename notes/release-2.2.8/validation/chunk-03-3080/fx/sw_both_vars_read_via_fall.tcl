proc p {y} {set r 0; set s 1; switch -- $y {a - b {set r AB; set s AB} default {incr r; incr s}}; puts "$r $s"}
p a
p z
