proc bump {n} {upvar 1 $n v; incr v}
proc c {f} {if {$f} {bump ::g}}
set g 1
c 1
puts $g
