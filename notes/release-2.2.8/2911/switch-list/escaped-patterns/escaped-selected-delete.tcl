interp create child
puts [switch -- a? {a\? {interp delete child}}; interp eval child {set x 1}]
