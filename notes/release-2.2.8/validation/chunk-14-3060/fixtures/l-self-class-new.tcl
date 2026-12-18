package require tcl::chan::events
oo::class create H {
    superclass ::tcl::chan::events
    method spawn {} { return [[self class] new] }
}
puts [[H new] spawn]
