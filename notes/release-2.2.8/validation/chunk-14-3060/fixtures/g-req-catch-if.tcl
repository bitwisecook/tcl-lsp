if {[catch {package require tcl::chan::core} e]} {puts $e; return}
::tcl::chan::core create ::O
