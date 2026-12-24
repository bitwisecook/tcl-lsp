proc p {} {set x 3; set n x; apply {{n} {upvar 1 $n v; puts $v}} $n}
p
