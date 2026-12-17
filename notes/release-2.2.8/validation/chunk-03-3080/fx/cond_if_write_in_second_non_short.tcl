proc p {c} {set r 0; if {$c < 5 && [set r 1] > 0} {puts T}; puts $r}
p 1
p 9
