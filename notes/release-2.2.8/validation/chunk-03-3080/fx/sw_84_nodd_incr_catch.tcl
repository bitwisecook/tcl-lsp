proc p {y} {set r 0; switch $y {a {set r A} default {incr r 3}}}
puts [catch {p a} m]:$m
puts [catch {p b} m]:$m
