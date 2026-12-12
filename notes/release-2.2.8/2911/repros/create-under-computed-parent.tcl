puts [interp eval [interp create parent] {interp create child}]
puts [interp eval {parent child} {set x VALUE}]
