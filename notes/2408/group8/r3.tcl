proc incr {args} {rename bump {}; proc bump {name} {upvar 1 $name v; set v 7}; return 0}
proc bump {name} {upvar 1 $name v; set v [expr {$v + 1}]}
proc c {} {set x 0; bump x; return $x}
proc go {} {set y 0; incr y}
go
puts [c]
