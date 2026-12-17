proc bump {n} {upvar 1 $n v; incr v}
proc c {} {bump ::u}
catch {c} m
puts $m
puts [catch {set u} m2]
puts $m2
