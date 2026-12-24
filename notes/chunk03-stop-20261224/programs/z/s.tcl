proc h {} {uplevel 1 {incr n}}
proc p {} {set n 1; h; h; puts $n; set n 5; h; return $n}
puts [p]
