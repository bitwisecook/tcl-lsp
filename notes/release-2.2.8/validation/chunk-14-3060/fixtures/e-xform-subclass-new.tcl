package require tcl::transform::core
oo::class create H {
    superclass ::tcl::transform::core
}
set h [H new]
puts [info object class $h]
