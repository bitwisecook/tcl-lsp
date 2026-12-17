proc p {y} {set r 0; switch $y {a - b {set r AB} default {incr r 3}}; set r}
puts [p a]
puts [p b]
puts [p c]
