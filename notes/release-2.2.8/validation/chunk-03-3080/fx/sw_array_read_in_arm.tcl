proc p {y} {set r(x) 1; switch -- $y {a - b {set r(x) 2} default {incr r(x) 10}}; puts $r(x)}
p a
p z
