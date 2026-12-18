package require tcl::chan::events
oo::class create H {
    superclass ::tcl::chan::events
    method go {} { my Allowance read 1 }
}
[H new] go
