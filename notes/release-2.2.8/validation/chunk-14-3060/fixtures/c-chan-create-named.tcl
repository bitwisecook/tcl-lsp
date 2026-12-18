package require tcl::chan::events
oo::class create H {
    superclass ::tcl::chan::events
    method read {ch n} { return abc }
    method write {ch d} { return [string length $d] }
}
H create ::hh
set ch [chan create {read write} ::hh]
close $ch
