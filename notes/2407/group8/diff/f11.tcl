proc a {} {set y 1; b y; return $y}
proc mk {} {proc ::b {name} {upvar 1 $name v; incr v 30}}
mk
puts [a]
