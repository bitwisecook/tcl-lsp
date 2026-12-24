proc w {s} {uplevel 1 $s}
proc q {} {set n 0; w {set n 4; set n 7}; puts $n}
q
