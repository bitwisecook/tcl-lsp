package require tcl::chan::events
oo::class create H {
    superclass ::tcl::chan::events
    method read {ch n} { return abc }
    method write {ch d} { return [string length $d] }
}
set h [H new]
set ch [chan create {read write} $h]
puts [read $ch 3]
puts -nonewline $ch hi
close $ch
