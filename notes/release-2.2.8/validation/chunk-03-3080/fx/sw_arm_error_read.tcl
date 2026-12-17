proc p {y} {set r 0; switch -- $y {a - b {set r AB} default {error "bad $r"}}; puts $r}
puts [catch {p a} m]:$m
puts [catch {p z} m]:$m
