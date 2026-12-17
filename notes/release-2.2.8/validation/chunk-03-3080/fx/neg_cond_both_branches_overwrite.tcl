proc p {c} {set r 0; if {$c} {set r 1} else {set r 2}; puts $r}
p 1
p 0
