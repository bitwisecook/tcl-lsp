proc p {} {uplevel 0 [list set v 9]; return $v}
puts [p]
