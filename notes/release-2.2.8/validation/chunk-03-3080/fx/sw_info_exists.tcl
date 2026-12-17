proc p {y} {set r 0; switch -- $y {a - b {set r AB} default {if {[info exists r]} {puts yes}}}; puts $r}
p a
p z
