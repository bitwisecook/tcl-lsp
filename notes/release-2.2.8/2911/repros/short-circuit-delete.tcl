interp create child
if {0 && [interp delete child]} {}
puts [interp eval child {set x VALUE}]
