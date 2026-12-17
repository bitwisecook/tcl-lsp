proc p {n} {set r 0; set i 0; while {$i < $n} {switch -- $i {0 - 1 {set r Z} default {append r +}}; incr i}; puts $r}
p 1
p 3
p 6
