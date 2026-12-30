proc p {} {set b true; set c [expr {+$b}]; return $c}
puts [catch p m]:$m
