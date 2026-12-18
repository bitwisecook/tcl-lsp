package require tcl::chan::core
oo::class create M {
    method mm {} {return 1}
}
oo::define ::tcl::chan::core mixin M
set o [::tcl::chan::core new]
puts [$o mm]
