package require tcl::chan::events
set o [::tcl::chan::events new]
set m watch
$o $m ch read
