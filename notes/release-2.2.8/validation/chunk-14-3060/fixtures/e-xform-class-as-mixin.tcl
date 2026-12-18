package require tcl::transform::core
oo::class create H {
    mixin ::tcl::transform::core
}
set h [H new]
