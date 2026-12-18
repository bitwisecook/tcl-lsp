package require tcl::chan::events
oo::class create H {superclass ::tcl::chan::events}
set h [H new]
$h watch ch
