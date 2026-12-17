proc kill {n} {upvar 1 $n v; unset v}
proc c {} {kill ::g}
set g 1
c
puts [catch {set g} m]
puts $m
