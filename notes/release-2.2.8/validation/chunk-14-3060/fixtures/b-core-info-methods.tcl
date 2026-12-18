package require tcl::chan::core
set o [::tcl::chan::core new]
puts [lsort [info object methods $o -all]]
