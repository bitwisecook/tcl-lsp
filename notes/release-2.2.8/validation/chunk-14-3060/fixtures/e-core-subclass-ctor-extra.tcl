package require tcl::chan::core
oo::class create H {
    superclass ::tcl::chan::core
    constructor {a} { set x $a }
}
H create ::h 1 2
