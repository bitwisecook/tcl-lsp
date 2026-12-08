proc bump {name} {upvar 1 $name v; incr v}
proc p {} {set n 1; bump n; return $n}
puts [p]
