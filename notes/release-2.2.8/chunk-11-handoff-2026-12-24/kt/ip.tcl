proc p {} {set n 5; set r [expr "\[set z $n\]"]; puts $n; set n 8; return $r,$n}
puts [p]
