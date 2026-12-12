interp create parent
interp eval parent {interp create child}
if {0 && [interp eval parent {interp delete child}]} {}
puts [interp eval {parent child} {set x VALUE}]
