proc p {} {uplevel 0 {set r [string le abc]}; return $r}
puts [p]
