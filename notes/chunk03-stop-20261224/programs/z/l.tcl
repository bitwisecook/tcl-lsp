proc h {} {uplevel 1 {puts $x}}
proc p {} {set x 3; puts $x; h}
p
