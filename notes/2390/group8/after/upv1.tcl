proc bump {name} {upvar 1 $name v; incr v}
proc p {} {set n 1; bump ::nosuch::n; return 5}
puts [catch {puts [p]} m]; puts $m
