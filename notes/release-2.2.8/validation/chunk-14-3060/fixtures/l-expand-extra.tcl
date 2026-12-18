package require tcl::chan::events
set a {::O x}
::tcl::chan::events create {*}$a
