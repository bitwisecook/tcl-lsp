proc p {c d} {set r 0; if {($c && $d) && [set r 1]} {}; puts $r}
p 1 1
p 0 0
p 1 0
p 0 1
