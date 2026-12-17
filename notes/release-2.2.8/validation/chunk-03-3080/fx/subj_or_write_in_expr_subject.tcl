proc p {c} {set r 0; switch -- [expr {$c || [set r 1]}] {0 - 1 {puts bool} default {puts D}}; puts $r}
p 1
p 0
