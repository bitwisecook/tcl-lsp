proc p {} {set x 3; apply {{} {upvar 1 x v; puts $v}}}
p
