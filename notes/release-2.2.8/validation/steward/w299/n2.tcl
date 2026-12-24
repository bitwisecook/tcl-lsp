proc p {} {set x 3; set f {{} {upvar 1 x v; puts $v}}; apply $f}
p
