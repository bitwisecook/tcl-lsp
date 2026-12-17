proc p {y} {set r 0; switch $y {a {puts A} default {incr r 3; puts $r}}}
p a
p b
