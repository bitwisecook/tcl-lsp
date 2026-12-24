proc h {b} {uplevel 1 $b}
proc p {} {h {h {eval [list set u 5]}}; return 1}
proc q {} {h {eval [list set v 6]; eval [list set w 7]}; eval [list set z 8]; return 2}
puts [p][q]
