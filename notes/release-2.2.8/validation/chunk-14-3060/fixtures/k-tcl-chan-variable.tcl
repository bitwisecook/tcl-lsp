package require tcl::chan::variable
set v {}
set c [tcl::chan::variable v]
close $c
