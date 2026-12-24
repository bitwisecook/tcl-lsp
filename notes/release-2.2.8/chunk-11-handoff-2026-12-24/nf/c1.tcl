proc p {} {set n 41; puts [apply {{} {uplevel 1 {incr n}}}]; puts $n}
p
