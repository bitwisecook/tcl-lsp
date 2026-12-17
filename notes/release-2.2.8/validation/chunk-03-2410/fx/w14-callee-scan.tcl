proc sc {n} {upvar 1 $n v; scan 77 %d v}
proc c {} {sc ::g}
set g 1
c
puts $g
