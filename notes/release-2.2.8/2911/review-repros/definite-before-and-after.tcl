if 1 {interp create child}
puts [interp eval child {set x 1}]
interp delete child
puts [interp eval child {set x 1}]
