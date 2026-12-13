interp create child; set code [catch {interp delete child missing}]; puts [interp eval child {set x 1}]
