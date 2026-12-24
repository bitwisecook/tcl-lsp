### y1
proc p {} { set d 1; for {set z 0} {0} {} { while {[incr w] < 3} { } }; return ok }
puts [catch p m]$m
### y2
proc p {a} { set d 1; for {set z 0} {$a > 100} {incr z} { puts $a; while {[incr w] < 3} { puts x }; set k 2 }; return ok }
foreach a {1} {puts [catch {p $a} m]$m}
### y3
proc p {} { return ok; while {[incr w] < 3} { puts x } }
puts [catch p m]$m
### y4
proc p {} { set a 1; while {$a > 100} { if {[incr w] < 3} { puts x } }; return ok }
puts [catch p m]$m
### y5
proc p {} { foreach a {1 2} { for {} {$a > 100} {incr a} { while {[incr w] < 3} {puts u} }}; return ok }
puts [catch p m]$m
### y6
proc p {} { foreach a {1 2} { for {} {$a > 100} {incr a} { if {[incr w] < 3} {puts u} }}; return ok }
puts [catch p m]$m
### y7
proc p {} { set a 1; if {$a > 100} {foreach x {1 2} { while {[incr w] < 3} {puts u} }}; return ok }
puts [catch p m]$m
