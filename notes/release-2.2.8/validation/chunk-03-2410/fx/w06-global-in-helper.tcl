proc helper {x} {global g; incr g 10}
proc bump {n} {upvar 1 $n v; helper $n; incr v}
proc c {} {bump ::g}
set g 1
c
puts $g
