proc p {y} {set r 0; switch $y {a {set r A} default {incr r 3}}}
puts [p a]
puts [p b]
