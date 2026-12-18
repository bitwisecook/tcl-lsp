package require tcl::chan::events
oo::class create H {
    superclass ::tcl::chan::events
    method go {} { my nosuch }
}
[H new] go
