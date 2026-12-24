proc a {} {set {a(x y)} 1; string length [string trim $a(x y)]}
proc b {} {set {o p} {1 2}; set r [lindex ${o p} 0]}
puts [catch a m]:$m
puts [catch b m]:$m
