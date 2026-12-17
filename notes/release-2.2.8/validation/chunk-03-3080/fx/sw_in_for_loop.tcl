proc p {n} {set r 0; for {set i 0} {$i < $n} {incr i} {switch -- [expr {$i % 3}] {0 - 1 {set r A} default {lappend r $i}}}; puts $r}
p 1
p 3
p 5
