proc bump {n} {upvar 1 $n v; incr v}
proc c {} {bump {::g}; bump "::g"}
set g 1
c
puts $g
