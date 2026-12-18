package require tcl::chan::events
set o [oo::object new]
oo::objdefine $o mixin ::tcl::chan::events
$o allow read
