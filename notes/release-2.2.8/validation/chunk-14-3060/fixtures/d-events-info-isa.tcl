package require tcl::chan::events
set o [::tcl::chan::events new]
puts [info object isa object $o]
puts [info object isa class ::tcl::chan::events]
puts [info object isa typeof $o ::tcl::chan::events]
