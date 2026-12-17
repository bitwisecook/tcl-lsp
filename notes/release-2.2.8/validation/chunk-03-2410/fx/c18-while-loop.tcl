proc bump {n} {upvar 1 $n v; incr v}
proc c {} {set i 0; while {$i < 3} {bump ::g; incr i}}
set g 1
c
puts $g
