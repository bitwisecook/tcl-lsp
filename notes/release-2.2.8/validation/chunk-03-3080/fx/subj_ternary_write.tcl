proc p {c y} {set r 0; switch -- [expr {$c ? $y : [set r 1]}] {a - b {puts AB} default {puts D}}; puts $r}
p 1 a
p 0 a
