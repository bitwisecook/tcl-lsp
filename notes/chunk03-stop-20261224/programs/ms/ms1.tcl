proc p {} {set a 1; foreach {a b} [list 5 $a] break; puts $a,$b}
p
