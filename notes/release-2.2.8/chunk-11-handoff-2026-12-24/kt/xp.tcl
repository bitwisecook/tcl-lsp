proc bump {} {upvar 1 n n; incr n 4}
proc p {} {set n 5; set r 1; for {set i 0} "\$i < 3" {incr i} {incr r}; puts $n; set n 8; return $r,$n}
puts [p]
