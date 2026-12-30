proc p {} {set b off; set c [expr {$b-0}]; return $c}
puts [catch p m]:$m
