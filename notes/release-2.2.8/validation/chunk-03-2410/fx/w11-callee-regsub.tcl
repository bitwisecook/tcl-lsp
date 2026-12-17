proc rs {n} {upvar 1 $n v; regsub -all a $v X v}
proc c {} {rs ::g}
set g banana
c
puts $g
