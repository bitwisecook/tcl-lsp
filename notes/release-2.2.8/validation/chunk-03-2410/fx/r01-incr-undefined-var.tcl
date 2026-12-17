proc bump {n} {upvar 1 $n v; incr v}
proc c {} {catch {bump ::undefd} m; return $m}
puts [c]
puts [info exists undefd]
