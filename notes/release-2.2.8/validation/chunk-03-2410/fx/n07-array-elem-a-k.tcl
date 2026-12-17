proc bump {n} {upvar 1 $n v; incr v}
set a(k) 1
proc c {} {bump ::a(k)}
c
puts $a(k)
