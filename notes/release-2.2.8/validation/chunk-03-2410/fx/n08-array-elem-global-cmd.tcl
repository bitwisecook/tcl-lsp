proc bump {n} {upvar 1 $n v; incr v}
set g(x) 1
proc c {} {global g; bump g(x)}
c
puts $g(x)
