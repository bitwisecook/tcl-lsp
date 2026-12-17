proc bump2 {n {by 1}} {upvar 1 $n v; incr v $by}
proc c {} {bump2 ::g 5; bump2 ::g}
set g 1
c
puts $g
