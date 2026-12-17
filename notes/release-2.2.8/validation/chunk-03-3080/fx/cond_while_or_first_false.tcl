proc p {c} {set r 0; while {$c || [set r 7]} {break}; puts $r}
p 1
p 0
