proc p {y} {set r 0; catch {switch $y {a {set r A} default {incr r 3}}} m; puts "$m / $r"}
p -x
p a
p b
