interp create child; set code [catch {interp delete {} child}]; puts [interp eval child {set x 1}]
