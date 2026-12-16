proc p {} {set x 1; puts [unset x]; if {[info exists x]} {puts yes} else {puts no}}
p
