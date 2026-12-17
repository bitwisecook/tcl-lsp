proc bump {n} {upvar 1 $n v; incr v}
proc c {} {upvar #0 g x; upvar #0 g y; bump x; bump y}
set g 1
c
puts $g
