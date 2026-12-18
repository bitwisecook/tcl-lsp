package require tcl::transform::core
oo::class create H {
    superclass ::tcl::transform::core
    method hello {} { return hi }
}
set h [H new]
puts [$h hello]
