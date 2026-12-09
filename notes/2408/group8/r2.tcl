proc incr {args} {proc bump {name} {upvar 1 $name v; set v 42}; return 0}
proc bump {name} {upvar 1 $name v; set v [expr {$v + 1}]}
proc c {} {set x 0; bump x; return $x}
set y 0; incr y
puts [c]
