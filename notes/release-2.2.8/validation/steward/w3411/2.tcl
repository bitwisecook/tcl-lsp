proc w {} {uplevel 1 {puts $n}}
proc q {} {set n 4; w}
proc r {} {set n 9; list [w]}
q; r
