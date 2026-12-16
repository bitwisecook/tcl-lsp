proc p {x} { set r 0; if {$x} { set i 0; while {$i<2} { incr i } } else { set r 4 } }
puts "<[p 1]><[p 0]>"
proc q {} { set go 0; for {} {$go} {} { puts x }; incr go }
puts [q]
