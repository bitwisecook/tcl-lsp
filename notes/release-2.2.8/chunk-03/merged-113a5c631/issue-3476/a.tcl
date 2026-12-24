proc h {b} {uplevel 1 $b}
proc p {} {h {eval [list set unused 5]}; return 1}
proc q {} {h {eval [list set unused 5]}; return 2}
puts [p][q]
