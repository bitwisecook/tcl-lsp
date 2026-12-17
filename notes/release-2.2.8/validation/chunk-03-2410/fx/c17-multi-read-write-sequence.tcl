proc bump {n} {upvar 1 $n v; incr v}
proc c {} {bump ::g}
set g 1
puts $g
c
puts $g
set g 7
c
puts $g
