proc p {x} {set n 1; if {$x} {puts $n} else {puts no}; set r [catch {set n 5; set k 2} m]; puts $r}
p 0
p 1
