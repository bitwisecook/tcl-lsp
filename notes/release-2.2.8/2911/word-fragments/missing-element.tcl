set a(other) 1; if 1 {interp create child}; catch {list "prefix$a(missing) [interp delete child]"}; puts [interp eval child {set x 1}]
