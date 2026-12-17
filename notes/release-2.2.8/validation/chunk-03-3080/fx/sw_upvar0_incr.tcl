proc p {y} {set r 10; switch -- $y {a - b {set r 1} default {upvar 0 r al; incr al 5}}; puts $r}
p a
p z
