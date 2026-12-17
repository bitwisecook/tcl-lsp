proc p {y} {set r 0; switch -glob $y {a* - b* {set r AB} default {append r z}}; set r}
puts [p ax]
puts [p bx]
puts [p c]
