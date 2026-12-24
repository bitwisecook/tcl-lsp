proc h {b} {uplevel 1 $b}
proc p {} {set x 3; h {puts $x}}
p
