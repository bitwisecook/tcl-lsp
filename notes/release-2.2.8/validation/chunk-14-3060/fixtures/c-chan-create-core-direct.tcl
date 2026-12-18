package require tcl::chan::core
set h [::tcl::chan::core new]
set ch [chan create {read} $h]
close $ch
