package require tcl::chan::core
catch {info body ::tcl::chan::core} e
puts $e
