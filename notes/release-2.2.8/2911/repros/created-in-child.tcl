interp create parent
puts [interp eval parent {interp create child; interp eval child {set x VALUE}}]
puts [interp eval {parent child} {set x VALUE}]
