proc p {y} {set r 0; switch -- $y {a - b {set r AB} default {puts [string length $r]}}; puts $r}
p a
p z
