proc bump {n} {upvar 1 $n v; incr v}
proc c {x} {switch $x {a {bump ::g} default {}}}
set g 1
c a
puts $g
