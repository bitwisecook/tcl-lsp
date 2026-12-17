proc p {y} {set r 0; switch -- $y {a - b {set r AB} default {set r D}}; set r}
puts [p a]
puts [p z]
