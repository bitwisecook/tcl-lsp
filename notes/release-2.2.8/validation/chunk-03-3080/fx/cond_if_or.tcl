proc p {c} {set r 0; if {$c || [set r 1]} {puts then} else {puts else}; puts $r}
p 1
p 0
