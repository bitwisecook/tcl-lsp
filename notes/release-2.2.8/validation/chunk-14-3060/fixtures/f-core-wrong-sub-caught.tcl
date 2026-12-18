package require tcl::chan::core
catch {::tcl::chan::core frobnicate} e
puts $e
