proc bump {} {upvar 1 n n; incr n 4}
set n 5
set r [string length [expr "\[incr n\]"]]
puts $n
set n 8
puts $r,$n
