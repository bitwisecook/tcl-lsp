package require tcl::transform::core
oo::class create M {
    method mm {} {return 1}
}
oo::define ::tcl::transform::core mixin M
set o [::tcl::transform::core new]
puts [$o mm]
