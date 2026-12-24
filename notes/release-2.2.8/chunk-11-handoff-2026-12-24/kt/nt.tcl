proc bump {} {upvar 1 n n; incr n 4}
set n 5
set r 0
while "\[incr n\] < 9" {incr r}
puts $n
set n 8
puts $r,$n
