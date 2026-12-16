interp create child; interp create other; interp create {other nested}; set code [catch {interp delete other {other nested} child}]; puts [interp eval child {set x 1}]
