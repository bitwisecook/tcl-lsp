package require tcl::chan::core
catch {info class constructor ::tcl::chan::core} e
puts $e
