package require tcl::transform::core
set o [::tcl::transform::core new]
oo::objdefine $o method only {} {return 1}
puts [$o only]
