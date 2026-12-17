proc p {y} {set r 0; switch -- $y {a - b {set r AB} default {puts [string map {0 zero} $r]}}; puts end}
p a
p z
