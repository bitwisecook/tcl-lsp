package require tcl::chan::events
oo::class create H {
    superclass ::tcl::chan::events
    destructor { puts bye }
}
[H new] destroy
