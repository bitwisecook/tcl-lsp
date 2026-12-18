package require tcl::chan::events
oo::class create A {superclass ::tcl::chan::events}
oo::class create B {superclass A}
puts [info class superclasses B]
B new
