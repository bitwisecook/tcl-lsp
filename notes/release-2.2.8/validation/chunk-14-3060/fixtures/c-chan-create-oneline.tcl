package require tcl::chan::events
set ch [chan create {read write} [::tcl::chan::events new]]
