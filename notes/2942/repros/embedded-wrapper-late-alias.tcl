proc deep {} {uplevel 3 {::set x 2}}
interp alias {} target {} deep
proc w2 {} {set result [target]}
proc w1 {} {w2}
proc outer {} {set x 1; w1; return $x}
puts [outer]
