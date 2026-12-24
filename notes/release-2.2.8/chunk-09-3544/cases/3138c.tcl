package require tcl::chan::core
oo::define ::tcl::chan::core method extra {} {return 1}
set o [::tcl::chan::core new]
$o extra 1 2
$o extra
