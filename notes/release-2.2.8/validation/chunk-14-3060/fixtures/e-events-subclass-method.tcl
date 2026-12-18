package require tcl::chan::events
oo::class create H {
    superclass ::tcl::chan::events
    method hello {} { return hi }
}
set h [H new]
puts [$h hello]
