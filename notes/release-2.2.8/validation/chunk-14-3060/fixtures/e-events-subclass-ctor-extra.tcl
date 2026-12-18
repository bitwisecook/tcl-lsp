package require tcl::chan::events
oo::class create H {
    superclass ::tcl::chan::events
    constructor {a} { set x $a }
}
H create ::h 1 2
