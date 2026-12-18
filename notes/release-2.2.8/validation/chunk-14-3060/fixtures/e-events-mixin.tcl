package require tcl::chan::events
oo::class create M {
    method mm {} {return 1}
}
oo::define ::tcl::chan::events mixin M
set o [::tcl::chan::events new]
puts [$o mm]
