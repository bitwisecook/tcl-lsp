if 1 {interp create child}; catch {interp delete child; error later}; puts [interp eval child {set x 1}]
