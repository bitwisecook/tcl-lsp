proc p {} { set a 1; set a 2; return $a }
puts [p]
proc q {} { set a 1; return 5 }
puts [q]
proc r {} { set d 1; set d 2; return }
puts "<[r]>"
