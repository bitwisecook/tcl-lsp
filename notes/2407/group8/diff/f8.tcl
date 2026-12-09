proc a {} {set y 1; b y; return $y}
set cmd a
puts [catch {$cmd} m]
proc b {name} {upvar 1 $name v; set v 4}
puts [a]
