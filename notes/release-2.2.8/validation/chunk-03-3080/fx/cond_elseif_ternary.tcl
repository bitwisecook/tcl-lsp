proc p {a c} {set r 0; if {$a} {puts A} elseif {$c ? 1 : [set r 6]} {puts B}; puts $r}
p 0 1
p 0 0
