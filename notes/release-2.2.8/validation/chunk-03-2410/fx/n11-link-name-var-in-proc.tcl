proc bump {n} {upvar 1 $n v; incr v}
proc c {} {set n ::g; bump $n}
set g 1
c
puts $g
