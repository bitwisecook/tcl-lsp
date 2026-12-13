if {0} {interp create other}; interp create child; set code [catch {interp delete other child}]; puts [interp eval child {set x 1}]
