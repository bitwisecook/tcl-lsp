package require tcl::chan::events
oo::class create H {
    superclass ::tcl::chan::events
    constructor {a} { next $a }
}
H new 1
