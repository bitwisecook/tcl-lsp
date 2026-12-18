package require tcl::chan::events
oo::class create H {
    superclass ::tcl::chan::events
    constructor {a} { next }
}
H new 1
