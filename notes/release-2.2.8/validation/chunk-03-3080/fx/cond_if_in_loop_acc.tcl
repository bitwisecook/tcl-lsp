proc p {l} {set r 0; foreach c $l {if {$c || [incr r]} {}}; puts $r}
p {1 0 0 1}
p {1 1}
