package require tcl::chan::events
oo::class create H {superclass ::tcl::chan::events}
H create ::h1
H create ::h2
puts [info class instances H]
