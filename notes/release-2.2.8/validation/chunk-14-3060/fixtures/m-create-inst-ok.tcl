package require tcl::chan::events
set e [::tcl::chan::events create ::E1]
$e allow read
$e watch ch read
$e finalize ch
