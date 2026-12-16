interp create kid
catch {set r [list [interp delete kid]]}
puts [interp eval kid {set x 1}]
