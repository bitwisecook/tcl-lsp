package require tcl::chan::core
oo::class create H {
    superclass ::tcl::chan::core
    constructor {} { puts [self class] }
}
H new
