package require tcl::chan::events
if {[catch {::tcl::chan::events create ::O1} e]} {puts $e}
