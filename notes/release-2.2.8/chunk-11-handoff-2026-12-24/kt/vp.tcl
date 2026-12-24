proc bump {} {upvar 1 n n; incr n 4}
proc p {} {set n 5; set k incr; set r [expr "\[$k n\]"]; puts $n; set n 8; return $r,$n}
puts [p]
