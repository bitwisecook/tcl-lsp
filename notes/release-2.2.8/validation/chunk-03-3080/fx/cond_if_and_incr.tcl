proc p {c} {set r 0; if {$c && [incr r]} {}; puts $r}
p 1
p 0
