proc p {} {set v 1; upvar 1 x v; return 5}
puts [catch {puts [p]} m]; puts $m
