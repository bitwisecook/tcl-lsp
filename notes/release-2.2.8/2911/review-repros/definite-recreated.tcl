if 1 {interp create child}
interp delete child
catch {interp create child}
puts [interp eval child {set x 1}]
