package require tcl::chan::events
catch {::tcl::chan::events create} e
puts $e
