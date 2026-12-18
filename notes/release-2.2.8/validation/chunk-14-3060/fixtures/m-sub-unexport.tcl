package require tcl::chan::events
oo::class create H {
    superclass ::tcl::chan::events
    unexport allow
}
[H new] allow read
