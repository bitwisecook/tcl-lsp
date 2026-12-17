proc p {y} {set r 0; switch -- [string tolower $y] {a - b {set r AB} default {lappend r d}}; puts $r}
p A
p Z
