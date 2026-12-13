interp create child
proc Reset {} {set ignored [interp delete child]; interp create child}
Reset
puts [interp eval child {set x 1}]
