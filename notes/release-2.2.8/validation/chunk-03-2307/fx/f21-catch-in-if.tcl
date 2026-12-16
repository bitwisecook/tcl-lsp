proc p {x} { set r 0; if {$x} { catch {set r 3} } else { set r 4 } }
puts "<[p 1]><[p 0]>"
proc q {} { set r 0; catch {set r 3} res opts; set r 8 }
puts [q]
