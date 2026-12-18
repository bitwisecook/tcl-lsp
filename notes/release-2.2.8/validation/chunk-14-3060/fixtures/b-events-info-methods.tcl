package require tcl::chan::events
set o [::tcl::chan::events new]
puts [lsort [info object methods $o -all]]
