proc h {} {uplevel 1 {eval [list set unused 5]}}
proc p {} {h; return 1}
proc q {} {h; return 2}
puts [p][q]
