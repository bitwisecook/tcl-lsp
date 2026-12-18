package require tcl::chan::core
oo::class create H {
    superclass ::tcl::chan::core
    constructor {a b} {}
}
H create ::h 1 2
