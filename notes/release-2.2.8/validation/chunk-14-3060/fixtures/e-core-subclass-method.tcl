package require tcl::chan::core
oo::class create H {
    superclass ::tcl::chan::core
    method hello {} { return hi }
}
set h [H new]
puts [$h hello]
