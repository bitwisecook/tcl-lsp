package require tcl::chan::events
oo::class create H {
    mixin ::tcl::chan::events
}
set h [H new]
$h allow read
