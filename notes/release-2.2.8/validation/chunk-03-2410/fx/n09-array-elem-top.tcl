proc bump {n} {upvar 1 $n v; incr v}
set g(x) 1
bump g(x)
puts $g(x)
