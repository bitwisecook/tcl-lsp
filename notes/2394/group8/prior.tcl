proc p {} {set x [expr {[set y 0; return 7] + 1}]; return 2}
puts [p]
