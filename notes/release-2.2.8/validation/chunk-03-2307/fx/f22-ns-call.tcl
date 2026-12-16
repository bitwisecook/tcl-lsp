namespace eval ns { proc p {} { variable v; set a 1; set a 2 } }
puts [ns::p]
proc c {} { set x 1; incr x }
set cmd c
puts [$cmd]
