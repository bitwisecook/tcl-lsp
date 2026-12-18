package require tcl::chan::events
oo::class create H {
    superclass ::tcl::chan::events
    export Update
}
[H new] Update
