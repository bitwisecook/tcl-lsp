package require tcl::chan::events
oo::class create H {
    superclass ::tcl::chan::events
    constructor {args} { next }
}
H new 1 2 3
