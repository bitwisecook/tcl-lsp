proc bump {n} {upvar 1 $n v; incr v}
proc c {} {bump ::[set x g]}
set g 1
c
puts $g
