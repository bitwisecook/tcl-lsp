package require tcl::transform::core
oo::define ::tcl::transform::core method extra {} {return 1}
set o [::tcl::transform::core new]
puts [$o extra]
