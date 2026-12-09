proc a {} {set y 1; b y; return $y}
proc b {name} {upvar 1 $name v; set v 7}
rename b b2
proc b {name} {return 0}
puts [a]
