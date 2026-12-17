proc bump {n} {upvar 1 $n v; incr v}
proc c {} {set g 5; bump g; return $g}
set g 1
puts [c]
puts $g
