proc p {y} {set r 0; set body {incr r 4}; switch -- $y [list a - b {set r AB} default $body]; puts $r}
p a
p z
