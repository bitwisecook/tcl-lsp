interp create available
puts [interp eval available {set x 1}]
set resolved available
puts [interp eval $resolved {set x 2}]
interp delete available
