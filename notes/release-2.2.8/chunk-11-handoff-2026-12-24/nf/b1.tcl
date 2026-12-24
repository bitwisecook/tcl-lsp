proc h2 {} {upvar 2 x v; puts $v}
proc p {} {set x 1; apply {{} {h2}}; set x 5; puts $x}
p
