proc bump {n} {upvar 1 $n v; incr v}
set g 1
set n ::g
bump $n
puts $g
puts $n
