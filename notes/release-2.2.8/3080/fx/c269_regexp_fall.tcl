proc p {y} {set r 0; switch -regexp -- $y {^a - ^b {lappend r ab} default {set r D}}; puts $r}
p a1
p b1
p c
