package require tcl::chan::events
oo::class create H {
    superclass ::tcl::chan::events
    constructor {} { next; my allow read }
}
H new
