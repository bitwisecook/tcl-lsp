proc p {} {set x [expr {[::return 7] + 1}]; return 2}
puts [p]
