proc p {a b} {set r 0; if {$a || $b || [set r 1]} {puts T}; puts $r}
p 1 0
p 0 1
p 0 0
