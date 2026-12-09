proc incr {args} {uplevel 1 {set x 99}; return 0}
proc bump {name} {upvar 1 $name v; set v [expr {$v + 1}]; incr q}
proc bump {name} {upvar 1 $name v; set v [expr {$v + 1}]}
proc c {} {set x 0; bump x; return $x}
proc d {} {set x 0; bump x; return $x}
puts [c]
puts [d]
