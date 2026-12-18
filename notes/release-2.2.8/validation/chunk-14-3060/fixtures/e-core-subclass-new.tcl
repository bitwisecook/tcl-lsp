package require tcl::chan::core
oo::class create H {
    superclass ::tcl::chan::core
}
set h [H new]
puts [info object class $h]
