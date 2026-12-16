proc p {x} { set r 0; if {$x} { set r 5 } }
puts "<[p 1]><[p 0]>"
proc q {x} { set r 0; if {$x} { set r 5 } else { } }
puts "<[q 1]><[q 0]>"
