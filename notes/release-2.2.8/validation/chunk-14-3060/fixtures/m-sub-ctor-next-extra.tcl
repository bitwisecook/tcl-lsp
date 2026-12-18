package require tcl::chan::events
oo::class create H {
    superclass ::tcl::chan::events
    constructor {args} { next {*}$args }
}
H new 1
