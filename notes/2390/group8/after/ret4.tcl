proc q {} {return [expr {1 / 0}]}
proc p {} {set y [q]; return 3}
puts [catch {puts [p]} m]; puts $m
