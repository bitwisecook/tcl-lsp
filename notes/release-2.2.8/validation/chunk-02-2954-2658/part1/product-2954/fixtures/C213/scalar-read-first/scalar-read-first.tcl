proc p {} {puts "$x [eval {set x 1}]"}
p
