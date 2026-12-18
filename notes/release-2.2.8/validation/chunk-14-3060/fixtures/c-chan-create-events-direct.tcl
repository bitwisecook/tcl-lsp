package require tcl::chan::events
set h [::tcl::chan::events new]
set ch [chan create {read write} $h]
close $ch
