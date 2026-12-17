proc inner {n} {upvar 1 $n a; incr a 100}
proc outer {n} {upvar 1 $n b; inner b}
proc c {} {outer ::g}
set g 1
c
puts $g
