proc bump {n} {upvar 1 $n v; incr v}
proc w1 {n} {bump $n}
proc w2 {n} {w1 $n}
proc c {} {w2 ::g}
set g 1
c
puts $g
