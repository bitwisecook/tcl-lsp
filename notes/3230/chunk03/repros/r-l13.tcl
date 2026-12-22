proc p {x} {set n 1; if {$x} {puts $n}; set r [catch {set n [foo]} m]; puts $r}
p 0
p 1
