proc p {y} {set r 0; catch {switch -- $y {a - b {set r AB} default {error E}}}; puts $r}
p a
p z
