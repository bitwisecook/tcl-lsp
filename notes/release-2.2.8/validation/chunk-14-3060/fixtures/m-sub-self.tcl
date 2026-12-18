package require tcl::chan::events
oo::class create H {
    superclass ::tcl::chan::events
    method me {} { return [self] }
}
puts [[H new] me]
