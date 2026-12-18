package require tcl::transform::core
set o [::tcl::transform::core new]
puts [info object isa object $o]
puts [info object isa class ::tcl::transform::core]
puts [info object isa typeof $o ::tcl::transform::core]
