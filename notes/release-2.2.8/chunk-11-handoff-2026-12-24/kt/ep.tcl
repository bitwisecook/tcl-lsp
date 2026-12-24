proc p {} {set n 5; set r 0; if "\$n > 1" {set r 1}; puts $n; set n 8; return $r,$n}
puts [p]
