proc incr {args} {uplevel 2 {set x 99}; return 0}
proc helper {} {incr y}
proc bump2 {name} {upvar 1 $name v; set v 1; helper}
proc c2 {} {set x 0; bump2 x; return $x}
puts [c2]
