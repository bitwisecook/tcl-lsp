interp create child
puts [if 0 {interp delete child}; interp eval child {set x VALUE}]
