proc p {c} {set r 0; if {$c || [set r 1]} {}; set r 9; puts $r}
p 1
p 0
