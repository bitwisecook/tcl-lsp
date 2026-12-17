proc p {y} {set r 0; switch $y {a {set r A} default {lappend r d}}; return $r}
puts [p a]
puts [p b]
