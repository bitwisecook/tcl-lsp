proc p {} {set n 5; set r [expr "\[set n 9\]"]; puts $n; set n 8; return $r,$n}
puts [p]
