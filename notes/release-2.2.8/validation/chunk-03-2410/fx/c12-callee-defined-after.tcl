proc c {} {bump ::g}
proc bump {n} {upvar 1 $n v; incr v}
set g 1
c
puts $g
