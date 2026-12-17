proc r {n k} {if {$k > 0} {r $n [expr {$k-1}]}; upvar 1 $n v; incr v}
proc c {} {r ::g 3}
set g 1
c
puts $g
