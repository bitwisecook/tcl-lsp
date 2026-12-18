package require tcl::chan::events
oo::class create H {
    superclass ::tcl::chan::events
    method spawn {} { return [[self class] create ::child] }
}
puts [[H new] spawn]
