package require tcl::chan::core
oo::class create H {
    mixin ::tcl::chan::core
}
set h [H new]
