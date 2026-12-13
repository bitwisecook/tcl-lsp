if 1 {interp create child}; catch {list "prefix [interp delete child] $missing"}; puts [interp eval child {set x 1}]
