if 1 {interp create child}
proc Remove {} {interp delete child}
puts [interp eval child {set x 1}]
