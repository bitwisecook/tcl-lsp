proc bump {name} {upvar 1 $name v; incr v}
proc twice {name} {upvar 1 $name w; bump w; bump w}
proc c {} {set x 0; twice x; return $x}
puts [c]
