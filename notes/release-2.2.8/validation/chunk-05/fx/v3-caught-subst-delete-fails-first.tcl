interp create kid
catch {set r [list [interp delete nope kid]]}
puts [interp eval kid {set x 1}]
