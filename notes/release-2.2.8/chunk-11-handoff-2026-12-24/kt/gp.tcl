proc p {} {set n 5; set r [expr "\x24n + 1"]; puts $n; set n 8; return $r,$n}
puts [p]
