proc set {args} {return 3}
proc bump {name} {upvar 1 $name v; incr v}
proc c {} {incr x 0; bump x; return $x}
puts [c]
