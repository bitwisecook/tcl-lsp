proc p {y} {set r 0; switch -- $y {a - b {unset r} default {puts [info exists r]}}; puts [info exists r]}
p a
p z
