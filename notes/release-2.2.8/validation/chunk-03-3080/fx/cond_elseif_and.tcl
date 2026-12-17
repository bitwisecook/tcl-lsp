proc p {a c} {set r 0; if {$a} {puts A} elseif {$c && [set r 1]} {puts B}; puts $r}
p 1 1
p 0 1
p 0 0
