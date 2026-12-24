proc p {} {set b break; set x 1; set y 2; foreach {x y} [list $y $x] $b; puts $x$y}
puts [catch p r]$r
