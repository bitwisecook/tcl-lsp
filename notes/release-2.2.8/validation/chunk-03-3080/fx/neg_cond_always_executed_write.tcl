proc p {c} {set r 0; if {[set r 1] && $c} {puts T}; puts $r}
p 1
p 0
