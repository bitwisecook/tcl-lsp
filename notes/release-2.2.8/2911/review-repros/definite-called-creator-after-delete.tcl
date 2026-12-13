if 1 {interp create child}
interp delete child
proc New {} {interp create child}
New
puts [interp eval child {set x 1}]
