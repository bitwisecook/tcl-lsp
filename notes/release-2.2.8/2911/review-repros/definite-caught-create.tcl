catch {interp create child}
interp delete child
puts [interp eval child {set x 1}]
