proc la {n} {upvar 1 $n v; lassign {Q R} v}
proc c {} {la ::g}
set g 1
c
puts $g
