package require tcl::chan::core
set o [::tcl::chan::core new]
oo::objdefine $o method only {} {return 1}
puts [$o only]
