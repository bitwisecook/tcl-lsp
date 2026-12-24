proc p {} {set n 5; set x 2; set r [expr "$x + \$n"]; puts $n; set n 8; return $r,$n}
puts [p]
