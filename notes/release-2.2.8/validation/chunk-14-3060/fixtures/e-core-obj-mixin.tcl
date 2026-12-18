package require tcl::chan::core
oo::class create M {
    method mm {} {return 1}
}
set o [::tcl::chan::core new]
oo::objdefine $o mixin M
puts [$o mm]
