proc p {f} {set x 3; apply $f}
p {{} {upvar 1 x v; puts $v}}
