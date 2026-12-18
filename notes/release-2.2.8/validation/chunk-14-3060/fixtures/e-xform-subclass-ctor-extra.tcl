package require tcl::transform::core
oo::class create H {
    superclass ::tcl::transform::core
    constructor {a} { set x $a }
}
H create ::h 1 2
