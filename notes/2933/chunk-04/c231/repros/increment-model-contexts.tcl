proc p {} {set x 9223372036854775807; set n 3; incr x; return $x}
puts [list procedure [p]]
set x 9223372036854775807; set n 3; incr x; puts [list top $x]
set x 9223372036854775807; set n 3; for {set i 0} {$i < 1} {incr i} {incr x}; puts [list simulated $x]
