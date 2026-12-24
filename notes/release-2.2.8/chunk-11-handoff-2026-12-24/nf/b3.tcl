proc p {} {set f {{} {upvar 1 x v; puts $v}}; set x 3; apply $f}
p
