proc p {} { set i 0; while {$i < 3} { incr i } }
puts "<[p]>"
proc q {} { set s 0; for {set i 0} {$i < 3} {incr i} { incr s $i } }
puts "<[q]>"
proc r {} { set s 0; foreach x {1 2 3} { incr s $x } }
puts "<[r]>"
