package require tcl::chan::events
set o [::tcl::chan::events new]
set c [oo::copy $o ::cp]
