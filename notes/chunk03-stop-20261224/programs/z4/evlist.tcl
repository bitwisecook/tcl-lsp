proc p {} {eval [list set v 9]; return $v}
puts [p]
