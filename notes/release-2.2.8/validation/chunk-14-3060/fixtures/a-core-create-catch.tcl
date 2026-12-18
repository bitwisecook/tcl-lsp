package require tcl::chan::core
if {[catch {::tcl::chan::core create ::O1} e]} {puts $e}
