proc incr {args} {puts "shadowed"; return 0}
proc bump {name} {upvar 1 $name v; set v [expr {$v + 1}]}
proc c {} {set x 0; bump x; return $x}
puts [c]
