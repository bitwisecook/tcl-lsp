package require tcl::chan::events
set o [::tcl::chan::events new]
oo::objdefine $o method only {} {return 1}
puts [$o only]
