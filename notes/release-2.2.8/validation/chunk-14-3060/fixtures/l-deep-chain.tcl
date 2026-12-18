package require tcl::chan::events
oo::class create A {superclass ::tcl::chan::events}
oo::class create B {superclass A}
B create ::b
::b allow read
::b watch ch read
