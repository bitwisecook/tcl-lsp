proc bump {n} {upvar 1 $n v; incr v}
set g 1
if {$g == 1} {bump g}
puts $g
