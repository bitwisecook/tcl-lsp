proc p {c} {set r 0; if {$c || [set r 1]} {set r 2} else {set r 3}; puts $r}
p 1
p 0
