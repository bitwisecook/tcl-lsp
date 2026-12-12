interp create parent
interp eval parent {interp create child}
puts [interp eval parent {interp eval child {set x VALUE}}]
