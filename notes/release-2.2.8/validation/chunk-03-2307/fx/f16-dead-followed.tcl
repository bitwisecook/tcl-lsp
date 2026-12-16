proc p {} { set a 1; set a 2; puts $a; set b 3; puts $b }
puts "<[p]>"
proc q {} { set u 1; set v 2; expr {$v + 1} }
puts [q]
proc r {} { set x 5; incr x; puts $x; set y 9; string length abc }
puts [r]
