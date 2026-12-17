proc p {c y} {set r 0; if {$c} {switch -- $y {a - b {set r AB} default {lappend r d}}}; puts $r}
p 1 a
p 1 z
p 0 a
