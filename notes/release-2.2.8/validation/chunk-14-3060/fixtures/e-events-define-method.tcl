package require tcl::chan::events
oo::define ::tcl::chan::events method extra {} {return 1}
set o [::tcl::chan::events new]
puts [$o extra]
