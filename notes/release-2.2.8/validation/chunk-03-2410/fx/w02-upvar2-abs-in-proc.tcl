proc deep {n} {upvar 2 $n v; incr v}
proc mid {n} {deep $n}
proc c {} {mid ::g}
set g 1
c
puts $g
