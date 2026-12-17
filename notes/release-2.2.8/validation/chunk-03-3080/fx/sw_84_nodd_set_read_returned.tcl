proc p {y} {set r 0; switch $y {a {set r A} default {set r}}}
puts [p a]
puts [p b]
