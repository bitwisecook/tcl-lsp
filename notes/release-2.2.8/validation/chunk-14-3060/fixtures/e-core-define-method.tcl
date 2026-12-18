package require tcl::chan::core
oo::define ::tcl::chan::core method extra {} {return 1}
set o [::tcl::chan::core new]
puts [$o extra]
