interp create child
puts [switch -- b {a {interp delete child}}; interp eval child {set x 1}]
