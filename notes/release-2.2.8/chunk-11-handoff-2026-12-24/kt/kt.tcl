proc bump {} {upvar 1 n n; incr n 4}
set n 5
set r [expr "\[set n\] + 1"]
puts $n
set n 8
puts $r,$n
