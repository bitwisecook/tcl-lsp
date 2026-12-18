package require tcl::chan::events
catch {::tcl::chan::events frobnicate} e
puts $e
