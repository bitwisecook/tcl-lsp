interp create child
puts [eval {interp delete} child; interp eval child {set x 1}]
