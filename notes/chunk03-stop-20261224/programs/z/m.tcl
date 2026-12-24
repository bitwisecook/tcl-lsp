set b {set x 3; puts $x; set y [expr {$x + 1}]; return $y}
proc p {} $b
set n q
proc $n {} {set x 3; puts $x}
puts [p]; q
