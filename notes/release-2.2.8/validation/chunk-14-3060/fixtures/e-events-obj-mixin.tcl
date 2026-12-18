package require tcl::chan::events
oo::class create M {
    method mm {} {return 1}
}
set o [::tcl::chan::events new]
oo::objdefine $o mixin M
puts [$o mm]
