proc bump {n} {upvar 1 $n v; incr v}
proc wrap {n} {bump $n}
proc c {} {wrap ::g}
set g 1
c
puts $g
