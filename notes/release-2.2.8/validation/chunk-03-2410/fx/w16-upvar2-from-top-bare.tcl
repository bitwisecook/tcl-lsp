proc deep {n} {upvar 2 $n v; incr v}
proc mid {n} {deep $n}
set g 1
mid ::g
puts $g
