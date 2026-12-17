proc bump {n} {upvar 1 $n v; incr v}
set g 1
apply {{n} {bump $n}} ::g
puts $g
