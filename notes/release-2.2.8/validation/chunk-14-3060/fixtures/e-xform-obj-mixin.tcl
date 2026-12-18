package require tcl::transform::core
oo::class create M {
    method mm {} {return 1}
}
set o [::tcl::transform::core new]
oo::objdefine $o mixin M
puts [$o mm]
