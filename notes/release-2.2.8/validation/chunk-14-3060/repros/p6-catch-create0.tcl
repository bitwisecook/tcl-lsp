package require tcl::chan::core
catch {::tcl::chan::core create} e
puts $e
