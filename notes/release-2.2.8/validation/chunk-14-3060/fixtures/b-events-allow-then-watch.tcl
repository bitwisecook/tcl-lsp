package require tcl::chan::events
set o [::tcl::chan::events new]
$o allow read
$o watch ch {read}
$o disallow read
$o finalize ch
