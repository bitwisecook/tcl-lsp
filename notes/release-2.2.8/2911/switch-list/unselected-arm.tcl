puts [switch -- a {a {set y 0} b {interp create child}}; interp eval child {set x 1}]
