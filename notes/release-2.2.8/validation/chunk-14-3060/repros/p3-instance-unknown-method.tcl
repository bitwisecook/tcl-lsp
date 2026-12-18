package require tcl::chan::events
set e [::tcl::chan::events create ::E1]
$e nosuch
$e watch ch
