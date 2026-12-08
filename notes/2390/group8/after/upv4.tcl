proc bump {name} {upvar 1 $name v(1); incr v(1)}
proc p {} {set n 1; bump n; return 5}
puts [catch {puts [p]} m]; puts $m
