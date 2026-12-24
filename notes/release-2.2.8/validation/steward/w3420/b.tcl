proc p {} {set x 1; puts [set x 7]; return $x}
puts [p]
