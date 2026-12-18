package require tcl::chan::events
catch {info class constructor ::tcl::chan::events} e
puts $e
