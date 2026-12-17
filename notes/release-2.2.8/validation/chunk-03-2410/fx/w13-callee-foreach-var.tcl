proc fe {n} {upvar 1 $n v; foreach v {1 2 3} {}}
proc c {} {fe ::g}
set g 1
c
puts $g
