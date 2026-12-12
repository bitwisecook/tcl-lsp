puts [interp eval {} {interp create child}; interp eval child {set x VALUE}]
