set arms [list a {interp create child}]
puts [switch -- a $arms; interp eval child {set x 1}]
