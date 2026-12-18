package require tcl::chan::events
oo::class create H {
    superclass ::tcl::chan::events
    method read {ch n} { return abc }
}
set e [::tcl::chan::events create ::E1]
$e allow read
set h [H new]
$h watch ch read
$h 
H create ::hh
::hh 
set o [::tcl::chan::events new]
$o 
