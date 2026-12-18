package require tcl::chan::events
oo::class create H {
    superclass ::tcl::chan::events
    method go {} { my allow read; my disallow read; my finalize ch }
}
[H new] go
