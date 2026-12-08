proc b {m} {set v 0; upvar 1 $m v; incr v}
proc p {} {set n 1; b n; return 5}
puts [p]
