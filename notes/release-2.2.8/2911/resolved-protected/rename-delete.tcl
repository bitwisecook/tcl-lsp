rename eval run; interp create child; puts [run {interp delete child}]; puts [interp eval child {set x 1}]
