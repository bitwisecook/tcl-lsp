proc bump {name} {upvar 1 $name v; set v [expr {$v + 1}]}
proc c {} {set x 0; bump x; return $x}
proc user {} {set y 0; return $y}
puts [c]
puts [user]
