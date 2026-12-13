interp create child; set code [catch {interp delete missing child}]; puts [interp eval child {set x 1}]
