proc p {} {set x [list [return -code ok 7]]; return 2}
puts [p]
