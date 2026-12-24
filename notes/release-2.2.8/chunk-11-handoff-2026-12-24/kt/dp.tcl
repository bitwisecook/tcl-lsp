proc p {} {set n 5; expr "\[incr n\]"; set r 1; puts $n; set n 8; return $r,$n}
puts [p]
