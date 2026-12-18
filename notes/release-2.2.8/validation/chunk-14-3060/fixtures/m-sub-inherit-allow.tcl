package require tcl::chan::events
oo::class create H {superclass ::tcl::chan::events}
set h [H new]
$h allow read
$h watch ch read
$h disallow read
