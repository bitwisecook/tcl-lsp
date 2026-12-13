if 1 {interp create child}
catch {list [error early] [interp delete child]}
interp delete child
puts [interp eval child {set x 1}]
