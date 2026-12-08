proc bump {name} {upvar 2 $name v; incr v}
proc p {} {set n 1; bump n; return $n}
puts [catch {puts [p]} m]; puts $m
