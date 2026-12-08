proc p {} {set x [string length [return -code error boom]]; return 2}
puts [catch {p} m]; puts $m
