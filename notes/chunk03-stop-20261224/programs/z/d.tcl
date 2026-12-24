proc h {b} {uplevel 1 $b}
proc p {} {set x 3; h {set y [expr {$x + 1}]; puts $y; if {$x > 2} {puts big}}}
p
