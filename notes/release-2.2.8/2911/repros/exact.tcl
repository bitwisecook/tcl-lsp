interp eval missingA {set x 1}
set v [interp eval missingB {set x 1}]
puts [interp eval missingC {set x 1}]
