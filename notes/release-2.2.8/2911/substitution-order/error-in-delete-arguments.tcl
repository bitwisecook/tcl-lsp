if 1 {interp create child}
catch {interp delete child [error early]}
puts [interp eval child {set x 1}]
