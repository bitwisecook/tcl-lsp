proc h {} {uplevel 1 {puts $x}}
proc p {} {set x 3; h}
proc q {} {set x 4; h}
p; q
