interp create child
interp create parent
puts [interp eval parent {interp eval child {set x VALUE}}]
