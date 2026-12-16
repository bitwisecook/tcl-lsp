interp create child; interp create other; set argv take; if {[llength $argv]} {interp delete other}; set code [catch {interp delete other child}]; puts [interp eval child {set x 1}]
