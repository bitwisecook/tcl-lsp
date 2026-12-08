proc bump {name} {set v 0; upvar 1 $name v; incr v}
proc p {} {set n 1; bump n; return $n}
puts [catch {puts [p]} m]; puts $m
