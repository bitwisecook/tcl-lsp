proc p {} {set b yes; set c [expr {$b*1}]; return $c}
puts [catch p m]:$m
