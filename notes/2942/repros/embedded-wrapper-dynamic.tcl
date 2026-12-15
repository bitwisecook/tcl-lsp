proc deep {} {uplevel 3 {::set x 2}}
proc w2 {} {set target deep; set result [$target]}
proc w1 {} {w2}
proc outer {} {set x 1; w1; return $x}
puts [outer]
