if 1 {interp create child}; catch {"prefix$missing" [interp delete child]}; puts [interp eval child {set x 1}]
