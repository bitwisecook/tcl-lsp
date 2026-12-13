if 1 {interp create child}
set code [catch {list [error early] [interp delete child]}]
puts [interp eval child {set x 1}]
