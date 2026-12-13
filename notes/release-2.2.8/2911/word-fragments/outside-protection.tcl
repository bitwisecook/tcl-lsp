set missing present; if 1 {interp create child}; list "prefix$missing [interp delete child]"; puts [interp eval child {set x 1}]
