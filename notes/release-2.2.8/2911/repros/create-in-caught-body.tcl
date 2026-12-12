puts [catch {interp create child}; interp eval child {set x VALUE}]
