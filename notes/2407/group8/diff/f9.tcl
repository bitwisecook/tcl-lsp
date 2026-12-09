proc a {} {set y 1; b y; return $y}
proc b {name} {upvar 1 $name v; incr v 10}
proc b {name} {upvar 1 $name v; incr v 20}
puts [a]
