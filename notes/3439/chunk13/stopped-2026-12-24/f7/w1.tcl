proc p {} {foreach a(1) {5 6} {}; return [array exists a]}
proc q {} {set i 1; foreach a($i) {5 6} {}; return [array exists a]}
proc r {} {set i 1; incr a($i); return [array exists a]}
proc s {} {incr a(1); return [array exists a]}
