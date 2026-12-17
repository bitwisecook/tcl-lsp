proc bump {n} {upvar 1 $n v; incr v}
proc c {} {bump [lindex {::g} 0]}
set g 1
c
puts $g
