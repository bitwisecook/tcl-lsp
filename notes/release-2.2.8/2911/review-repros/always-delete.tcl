interp create child
if {1} {interp delete child}
interp eval child {set x VALUE}
