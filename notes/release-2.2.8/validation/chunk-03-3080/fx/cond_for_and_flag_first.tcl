proc p {c} {set r 0; for {set i 0} {$c && [set r 9]} {incr i} {break}; puts $r}
p 1
p 0
