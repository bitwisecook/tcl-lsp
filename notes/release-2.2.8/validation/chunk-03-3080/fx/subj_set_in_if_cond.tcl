proc p {y} {set r 0; if {[switch -- [set r $y] {a - b {expr 1} default {expr 0}}]} {puts yes}; puts $r}
p a
p z
