interp create child
proc Remove {} {set ignored [interp delete child]}
puts [interp eval child {set x 1}]
