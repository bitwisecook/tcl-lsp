package require tcl::chan::events
oo::class create H {
    superclass ::tcl::chan::events
}
set h [H new]
puts [info object class $h]
