package require tcl::chan::core
set o [::tcl::chan::core new]
puts [info object isa object $o]
puts [info object isa class ::tcl::chan::core]
puts [info object isa typeof $o ::tcl::chan::core]
