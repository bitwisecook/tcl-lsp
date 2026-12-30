proc p {} {set b true; set c [expr {$b+0}]; return $c}
puts [catch p m]:$m
