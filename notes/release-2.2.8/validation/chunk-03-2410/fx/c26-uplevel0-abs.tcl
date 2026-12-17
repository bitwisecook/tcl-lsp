proc bump {n} {upvar 1 $n v; incr v}
proc c {} {uplevel #0 {bump ::g}}
set g 1
c
puts $g
