proc h {} {uplevel 1 {set z [expr {$x + 1}]; puts $z; if {$x > 3} {puts hi} else {puts lo}}}
proc p {} {set x 3; h}
proc q {} {set x 4; h}
p; q
