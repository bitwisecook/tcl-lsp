proc bump {n} {upvar 1 $n v; incr v}
proc c {n} {bump $n}
set g 1
c ::g
puts $g
