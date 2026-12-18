package require tcl::chan::events
oo::class create H {
    superclass ::tcl::chan::events
    self method make {} { return [my new] }
}
puts [H make]
