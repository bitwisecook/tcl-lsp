proc p {y} {set r 0; switch -- $y {a - b {set r 1} default {set q $r}}; puts [info exists q]}
p a
p z
