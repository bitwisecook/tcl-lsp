proc bump {n} {upvar 1 $n v; incr v}
proc c {} {foreach i {1 2 3} {bump ::g}}
set g 1
c
puts $g
